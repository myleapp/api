// Copied by sdk/generator from sdk/generator/templates/scala/src/main/scala/fr/myleapp/myle/Pagination.scala: edit the template.
package fr.myleapp.myle

import scala.concurrent.{ExecutionContext, Future}

/** One page of a list.
  *
  * @param data
  *   the items of this page
  * @param nextCursor
  *   the cursor of the next page, `None` on the last one
  * @param lastResponse
  *   the HTTP response this page came in
  */
final class Page[A] private[myle] (
    val data: List[A],
    val nextCursor: Option[String],
    val lastResponse: ResponseInfo,
    fetch: String => Page[A]
) {

  /** Whether a next page exists. */
  def hasMore: Boolean = nextCursor.isDefined

  /** The next page (a request), `None` on the last one. */
  def nextPage(): Option[Page[A]] = nextCursor.map(fetch)

  override def toString: String = s"Page(${data.size} items, nextCursor = $nextCursor)"
}

/** The items of a list, fetched a page at a time as you iterate: `foreach`, `iterator` and `lazyList` follow
  * `nextCursor` page after page; `firstPage()` takes one page; `toList(max)` collects. Each walk starts again from the
  * first page; nothing is fetched until you ask.
  *
  * {{{
  * for (company <- org.companies.list(ListCompaniesParams(q = Some("gaec")))) println(company.name)
  * val page = org.products.list().firstPage()
  * val first100 = org.products.list().toList(max = 100)
  * }}}
  */
final class Paginator[A] private[myle] (first: () => Page[A]) {

  /** The first page (a request). */
  def firstPage(): Page[A] = first()

  /** The pages, one after the other, each fetched when the iterator reaches it. */
  def pages: Iterator[Page[A]] = new Iterator[Page[A]] {
    private var state = 0 // 0: nothing fetched, 1: `current` not handed out yet, 2: `current` handed out, 3: done
    private var current: Page[A] = _

    def hasNext: Boolean = state match {
      case 0 =>
        current = first()
        state = 1
        true
      case 1 => true
      case 2 =>
        current.nextPage() match {
          case Some(p) =>
            current = p
            state = 1
            true
          case None =>
            state = 3
            false
        }
      case _ => false
    }

    def next(): Page[A] = {
      if (!hasNext) throw new NoSuchElementException("no more pages")
      state = 2
      current
    }
  }

  /** The items, page after page. */
  def iterator: Iterator[A] = pages.flatMap(_.data)

  /** The items, page after page, as a lazy list (a page is fetched when its first item is reached). */
  def lazyList: LazyList[A] = LazyList.from(iterator)

  /** Calls `f` on every item, page after page. */
  def foreach[U](f: A => U): Unit = iterator.foreach(f)

  /** The items in a list: every one, or the first `max` (no page is fetched past them). */
  def toList(max: Int = Int.MaxValue): List[A] = if (max <= 0) Nil else iterator.take(max).toList

  override def toString: String = "Paginator(…)"
}

/** One page of a list (`Future` client).
  *
  * @param data
  *   the items of this page
  * @param nextCursor
  *   the cursor of the next page, `None` on the last one
  * @param lastResponse
  *   the HTTP response this page came in
  */
final class FuturePage[A] private[myle] (
    val data: List[A],
    val nextCursor: Option[String],
    val lastResponse: ResponseInfo,
    fetch: String => Future[FuturePage[A]]
) {

  /** Whether a next page exists. */
  def hasMore: Boolean = nextCursor.isDefined

  /** The next page (a request), `None` on the last one. */
  def nextPage(): Future[Option[FuturePage[A]]] = nextCursor match {
    case Some(c) => fetch(c).map(Some(_))(ExecutionContext.parasitic)
    case None    => Future.successful(None)
  }

  override def toString: String = s"FuturePage(${data.size} items, nextCursor = $nextCursor)"
}

/** The items of a list (`Future` client), a page at a time: `firstPage()` then `nextPage()`, or `foreach` /
  * `toList(max)` which follow `nextCursor`. Nothing is fetched until you ask.
  *
  * {{{
  * org.products.list().toList(max = 100).foreach(products => println(products.size))
  * }}}
  */
final class FuturePaginator[A] private[myle] (first: () => Future[FuturePage[A]])(implicit ec: ExecutionContext) {

  /** The first page (a request). */
  def firstPage(): Future[FuturePage[A]] = first()

  /** Calls `f` on every page, one after the other; completes after the last one. */
  def foreachPage[U](f: FuturePage[A] => U): Future[Unit] = {
    def from(page: FuturePage[A]): Future[Unit] = {
      f(page)
      page.nextPage().flatMap {
        case Some(next) => from(next)
        case None       => Future.unit
      }
    }
    first().flatMap(from)
  }

  /** Calls `f` on every item, page after page; completes after the last one. */
  def foreach[U](f: A => U): Future[Unit] = foreachPage(_.data.foreach(f))

  /** The items in a list: every one, or the first `max` (no page is fetched past them). */
  def toList(max: Int = Int.MaxValue): Future[List[A]] = {
    def from(page: FuturePage[A], acc: Vector[A]): Future[List[A]] = {
      val all = acc ++ page.data.take(max - acc.size)
      if (all.size >= max) Future.successful(all.toList)
      else
        page.nextPage().flatMap {
          case Some(next) => from(next, all)
          case None       => Future.successful(all.toList)
        }
    }
    if (max <= 0) Future.successful(Nil) else first().flatMap(from(_, Vector.empty))
  }

  override def toString: String = "FuturePaginator(…)"
}
