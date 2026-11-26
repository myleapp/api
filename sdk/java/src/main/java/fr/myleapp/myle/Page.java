// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/Page.java: edit the template.
package fr.myleapp.myle;

import java.util.List;
import java.util.Optional;
import java.util.function.Function;

/**
 * One page of a list.
 *
 * <pre>{@code
 * Page<Product> page = org.products().list(ProductListParams.builder().limit(200).build()).firstPage();
 * while (true) {
 *     page.data().forEach(p -> System.out.println(p.name()));
 *     if (!page.hasMore()) break;
 *     page = page.nextPage().orElseThrow();
 * }
 * }</pre>
 *
 * @param <T> the items' type
 */
public final class Page<T> {
    private final List<T> data;
    private final String nextCursor;
    private final ResponseInfo lastResponse;
    private final Function<String, Page<T>> next;

    Page(List<T> data, String nextCursor, ResponseInfo lastResponse, Function<String, Page<T>> next) {
        this.data = data;
        this.nextCursor = nextCursor;
        this.lastResponse = lastResponse;
        this.next = next;
    }

    /**
     * The items of this page.
     *
     * @return the items (unmodifiable)
     */
    public List<T> data() {
        return data;
    }

    /**
     * The cursor of the next page.
     *
     * @return the cursor, or {@code null} on the last page
     */
    public String nextCursor() {
        return nextCursor;
    }

    /**
     * Whether a next page exists.
     *
     * @return {@code true} when {@link #nextCursor()} is set
     */
    public boolean hasMore() {
        return nextCursor != null;
    }

    /**
     * Fetches the next page.
     *
     * @return the next page, empty on the last one
     */
    public Optional<Page<T>> nextPage() {
        return nextCursor == null ? Optional.empty() : Optional.of(next.apply(nextCursor));
    }

    /**
     * The HTTP response this page came in.
     *
     * @return the response
     */
    public ResponseInfo lastResponse() {
        return lastResponse;
    }
}
