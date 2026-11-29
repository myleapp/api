// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/Paginator.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.databind.JsonNode;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Iterator;
import java.util.List;
import java.util.NoSuchElementException;
import java.util.Spliterator;
import java.util.Spliterators;
import java.util.function.Function;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;

/**
 * The items of a list, fetched a page at a time as you iterate: a {@code for} loop or {@link #stream()} follows
 * {@code nextCursor} until the last page; {@link #firstPage()} takes one page; {@link #toList(int)} at most so many
 * items. Nothing is fetched until you iterate, and each iteration starts again from the first page.
 *
 * <pre>{@code
 * for (Company company : org.companies().list(CompanyListParams.builder().q("gaec").build())) {
 *     System.out.println(company.name());
 * }
 * List<Article> first = org.articles().list().toList(1000);
 * }</pre>
 *
 * @param <T> the items' type
 */
public final class Paginator<T> implements Iterable<T> {
    private final Function<String, HttpCore.Answer> fetch;
    private final Function<JsonNode, T> parse;
    private final boolean followsCursor;

    Paginator(Function<String, HttpCore.Answer> fetch, Function<JsonNode, T> parse, boolean followsCursor) {
        this.fetch = fetch;
        this.parse = parse;
        this.followsCursor = followsCursor;
    }

    private Page<T> page(String cursor) {
        HttpCore.Answer answer = fetch.apply(cursor);
        JsonNode body = answer.body();
        List<T> items = new ArrayList<>();
        JsonNode data = Json.member(body, "data");
        if (data != null && data.isArray()) {
            for (JsonNode item : data) {
                items.add(item == null || item.isNull() ? null : parse.apply(item));
            }
        }
        String next = followsCursor ? Json.string(body, "nextCursor") : null;
        return new Page<>(Collections.unmodifiableList(items), next, answer.info(), this::page);
    }

    /**
     * The first page (one request).
     *
     * @return the first page
     */
    public Page<T> firstPage() {
        return page(null);
    }

    /**
     * The pages, one after the other, each fetched when reached.
     *
     * @return the pages
     */
    public Iterable<Page<T>> pages() {
        return () -> new Iterator<>() {
            private Page<T> current;
            private boolean started;

            @Override
            public boolean hasNext() {
                return !started || current.hasMore();
            }

            @Override
            public Page<T> next() {
                if (!hasNext()) {
                    throw new NoSuchElementException();
                }
                current = started ? current.nextPage().orElseThrow() : firstPage();
                started = true;
                return current;
            }
        };
    }

    /**
     * The items, page after page.
     *
     * @return an iterator fetching the pages as it goes
     */
    @Override
    public Iterator<T> iterator() {
        Iterator<Page<T>> pages = pages().iterator();
        return new Iterator<>() {
            private Iterator<T> items = Collections.emptyIterator();

            @Override
            public boolean hasNext() {
                while (!items.hasNext()) {
                    if (!pages.hasNext()) {
                        return false;
                    }
                    items = pages.next().data().iterator();
                }
                return true;
            }

            @Override
            public T next() {
                if (!hasNext()) {
                    throw new NoSuchElementException();
                }
                return items.next();
            }
        };
    }

    /**
     * The items as a sequential, lazy stream: {@code limit(n)} fetches no more pages than needed.
     *
     * @return the stream
     */
    public Stream<T> stream() {
        return StreamSupport.stream(Spliterators.spliteratorUnknownSize(iterator(), Spliterator.ORDERED), false);
    }

    /**
     * Every item, in a list (every page is fetched).
     *
     * @return the items (unmodifiable)
     */
    public List<T> toList() {
        return toList(Integer.MAX_VALUE);
    }

    /**
     * The first {@code max} items, in a list: no page is fetched once they are there.
     *
     * @param max how many items at most
     * @return the items (unmodifiable)
     */
    public List<T> toList(int max) {
        List<T> out = new ArrayList<>();
        if (max <= 0) {
            return Collections.unmodifiableList(out);
        }
        for (Iterator<T> it = iterator(); it.hasNext(); ) {
            out.add(it.next());
            if (out.size() >= max) {
                break;
            }
        }
        return Collections.unmodifiableList(out);
    }
}
