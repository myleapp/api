// Copied by sdk/generator from sdk/generator/templates/rust/src/pagination.rs: edit the template.

//! Lists: one [`Page`] at a time (`.send().await`), or every item as a [`Paginator`], a `Stream` that follows
//! `nextCursor` (`.stream()`).

use std::collections::VecDeque;
use std::fmt;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

use futures_core::Stream;
use serde::de::DeserializeOwned;
use serde::Deserialize;

use crate::transport::{decode, Core, Request, ResponseInfo};
use crate::Result;

#[derive(Deserialize)]
struct Envelope<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
    #[serde(rename = "nextCursor", default)]
    next_cursor: Option<String>,
}

/// Fetches the pages of one list call.
pub(crate) struct Lister<T> {
    core: Core,
    request: Request,
    follows_cursor: bool,
    _item: PhantomData<fn() -> T>,
}

impl<T> Clone for Lister<T> {
    fn clone(&self) -> Self {
        Self {
            core: self.core.clone(),
            request: self.request.clone(),
            follows_cursor: self.follows_cursor,
            _item: PhantomData,
        }
    }
}

impl<T: DeserializeOwned + Send + 'static> Lister<T> {
    pub(crate) fn new(core: Core, request: Request, follows_cursor: bool) -> Self {
        Self { core, request, follows_cursor, _item: PhantomData }
    }

    pub(crate) async fn page(&self, cursor: Option<String>) -> Result<Page<T>> {
        let mut request = self.request.clone();
        // The page's cursor replaces the one the caller gave (which starts the listing there).
        if let Some(cursor) = cursor {
            request.query.retain(|(name, _)| name != "cursor");
            request.query.push(("cursor".into(), cursor));
        }
        let raw = self.core.execute(&request).await?;
        let envelope: Envelope<T> = decode(&raw.body)?;
        Ok(Page {
            data: envelope.data,
            next_cursor: if self.follows_cursor { envelope.next_cursor } else { None },
            info: raw.info,
            lister: self.clone(),
        })
    }
}

/// One page of a list.
pub struct Page<T> {
    /// The items of this page.
    pub data: Vec<T>,
    /// The cursor of the next page, `None` on the last one.
    pub next_cursor: Option<String>,
    info: ResponseInfo,
    lister: Lister<T>,
}

impl<T: fmt::Debug> fmt::Debug for Page<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page").field("data", &self.data).field("next_cursor", &self.next_cursor).finish()
    }
}

impl<T: DeserializeOwned + Send + 'static> Page<T> {
    /// Whether another page follows.
    pub fn has_more(&self) -> bool {
        self.next_cursor.is_some()
    }

    /// The HTTP response of this page.
    pub fn info(&self) -> &ResponseInfo {
        &self.info
    }

    /// The next page, `None` on the last one.
    ///
    /// # Errors
    ///
    /// The [`Error`](crate::Error) of the call fetching it.
    pub async fn next_page(&self) -> Result<Option<Page<T>>> {
        match &self.next_cursor {
            None => Ok(None),
            Some(cursor) => self.lister.page(Some(cursor.clone())).await.map(Some),
        }
    }

    /// Every item from this page on, as a [`Paginator`].
    pub fn into_stream(self) -> Paginator<T> {
        let Page { data, next_cursor, lister, .. } = self;
        let mut paginator = Paginator::new(Ok(lister));
        paginator.state = State { buffer: data.into(), next: next_cursor.map_or(Next::End, Next::Cursor), ..paginator.state };
        paginator
    }
}

enum Next {
    Start,
    Cursor(String),
    End,
}

struct State<T> {
    lister: Option<Lister<T>>,
    failed: Option<crate::Error>,
    buffer: VecDeque<T>,
    next: Next,
}

type ItemStream<T> = Pin<Box<dyn Stream<Item = Result<T>> + Send>>;

/// Every item of a list, fetched a page at a time as you consume it: a `Stream` of `Result<T>` that follows
/// `nextCursor`. `paginator.next().await` needs no trait; `to_vec(max)` collects. An error ends the stream.
#[must_use = "a paginator fetches nothing until you consume it"]
pub struct Paginator<T> {
    state: State<T>,
    stream: Option<ItemStream<T>>,
}

impl<T> fmt::Debug for Paginator<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Paginator").finish_non_exhaustive()
    }
}

impl<T: DeserializeOwned + Send + 'static> Paginator<T> {
    /// A paginator over a list call, or yielding only the error that kept the call from being sent.
    pub(crate) fn new(lister: Result<Lister<T>>) -> Self {
        let (lister, failed) = match lister {
            Ok(lister) => (Some(lister), None),
            Err(e) => (None, Some(e)),
        };
        Self { state: State { lister, failed, buffer: VecDeque::new(), next: Next::Start }, stream: None }
    }

    fn started(&mut self) -> &mut ItemStream<T> {
        if self.stream.is_none() {
            let state = std::mem::replace(
                &mut self.state,
                State { lister: None, failed: None, buffer: VecDeque::new(), next: Next::End },
            );
            let stream = futures_util::stream::unfold(state, |mut st| async move {
                if let Some(e) = st.failed.take() {
                    st.next = Next::End;
                    return Some((Err(e), st));
                }
                loop {
                    if let Some(item) = st.buffer.pop_front() {
                        return Some((Ok(item), st));
                    }
                    let cursor = match std::mem::replace(&mut st.next, Next::End) {
                        Next::End => return None,
                        Next::Start => None,
                        Next::Cursor(cursor) => Some(cursor),
                    };
                    let lister = st.lister.as_ref()?;
                    match lister.page(cursor).await {
                        Ok(page) => {
                            st.buffer = page.data.into();
                            st.next = page.next_cursor.map_or(Next::End, Next::Cursor);
                        }
                        Err(e) => return Some((Err(e), st)),
                    }
                }
            });
            self.stream = Some(Box::pin(stream));
        }
        self.stream.get_or_insert_with(|| unreachable!())
    }

    /// The next item, `None` after the last one.
    pub async fn next(&mut self) -> Option<Result<T>> {
        let stream = self.started();
        std::future::poll_fn(|cx| stream.as_mut().poll_next(cx)).await
    }

    /// The items in a `Vec`: every one, or the first `max` (no page is fetched beyond them).
    ///
    /// # Errors
    ///
    /// The first [`Error`](crate::Error) met.
    pub async fn to_vec(mut self, max: Option<usize>) -> Result<Vec<T>> {
        let mut out = Vec::new();
        if max == Some(0) {
            return Ok(out);
        }
        while let Some(item) = self.next().await {
            out.push(item?);
            if max.is_some_and(|m| out.len() >= m) {
                break;
            }
        }
        Ok(out)
    }
}

impl<T: DeserializeOwned + Send + 'static> Stream for Paginator<T> {
    type Item = Result<T>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Result<T>>> {
        self.get_mut().started().as_mut().poll_next(cx)
    }
}

impl<T> Unpin for Paginator<T> {}
