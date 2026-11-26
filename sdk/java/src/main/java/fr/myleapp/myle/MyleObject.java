// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleObject.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.databind.node.ObjectNode;

/**
 * A model as the API returned it (every response record implements it): typed members, plus the JSON as received
 * (unknown members included), the {@code ETag} of a resource for {@code ifMatch}, and the HTTP response it came in.
 *
 * <pre>{@code
 * Product product = org.products().get("product_…");
 * product.etag();                     // "\"3\"": pass the product as ifMatch to update it safely
 * product.lastResponse().requestId(); // for Myle's support
 * product.toJson().get("someNewMember");
 * }</pre>
 */
public interface MyleObject {
    /**
     * What the record carries besides its members; {@link ResponseMeta#NONE} for one built by hand.
     *
     * @return the meta
     */
    ResponseMeta meta();

    /**
     * The {@code ETag} of this version of the resource, for {@code ifMatch}.
     *
     * @return the etag, or {@code null} when the API sent none (nested objects, list items)
     */
    default String etag() {
        ResponseMeta meta = meta();
        return meta == null ? null : meta.etag();
    }

    /**
     * The HTTP response this resource came in.
     *
     * @return the response, or {@code null} for a nested object, a list item or a record built by hand
     */
    default ResponseInfo lastResponse() {
        ResponseMeta meta = meta();
        return meta == null ? null : meta.response();
    }

    /**
     * The JSON object as received: camelCase members, the ones this SDK does not know included.
     *
     * @return a copy of the JSON, or {@code null} for a record built by hand
     */
    default ObjectNode toJson() {
        ResponseMeta meta = meta();
        return meta == null ? null : meta.json();
    }
}
