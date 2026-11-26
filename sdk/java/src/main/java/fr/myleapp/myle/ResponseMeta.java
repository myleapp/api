// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/ResponseMeta.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.ObjectNode;

/**
 * What a model carries besides its members: the JSON as received (unknown members included), the {@code ETag} of a
 * resource and the HTTP response it came in. It is the last component of every response record ({@code meta}) and
 * takes no part in the record's {@code equals} / {@code hashCode}: two records with the same members are equal,
 * whatever response they came in. Read it through {@link MyleObject#etag()}, {@link MyleObject#lastResponse()} and
 * {@link MyleObject#toJson()}.
 */
public final class ResponseMeta {
    /** The meta of a record built by hand: no JSON, no etag, no response. */
    public static final ResponseMeta NONE = new ResponseMeta(null, null, null);

    private final ObjectNode json;
    private final String etag;
    private final ResponseInfo response;

    private ResponseMeta(ObjectNode json, String etag, ResponseInfo response) {
        this.json = json;
        this.etag = etag;
        this.response = response;
    }

    /** A nested object's: its JSON only. */
    static ResponseMeta of(JsonNode json) {
        return new ResponseMeta(json instanceof ObjectNode o ? o : null, null, null);
    }

    /** A resource's: its JSON, the response's {@code ETag} and the response. */
    static ResponseMeta of(JsonNode json, ResponseInfo response) {
        String etag = response == null ? null : response.headers().firstValue("ETag").orElse(null);
        return new ResponseMeta(json instanceof ObjectNode o ? o : null, etag, response);
    }

    /**
     * The JSON object as received.
     *
     * @return a copy of it, or {@code null} for a record built by hand
     */
    public ObjectNode json() {
        return json == null ? null : json.deepCopy();
    }

    /**
     * The {@code ETag} of the response, for {@code ifMatch}.
     *
     * @return the etag, or {@code null} when the API sent none (or for a nested object)
     */
    public String etag() {
        return etag;
    }

    /**
     * The HTTP response the resource came in.
     *
     * @return the response, or {@code null} for a nested object or a record built by hand
     */
    public ResponseInfo response() {
        return response;
    }

    /** Always {@code true} for another meta: the meta takes no part in the equality of its record. */
    @Override
    public boolean equals(Object other) {
        return other instanceof ResponseMeta;
    }

    @Override
    public int hashCode() {
        return 0;
    }

    @Override
    public String toString() {
        return etag == null ? "ResponseMeta" : "ResponseMeta[etag=" + etag + "]";
    }
}
