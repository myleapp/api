// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleClientBuilder.java: edit the template.
package fr.myleapp.myle;

import java.net.http.HttpClient;
import java.time.Duration;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.regex.Pattern;

/**
 * Builds a {@link MyleClient}: {@code MyleClient.builder().apiKey("…").build()}. Every setting has a default; the
 * API key is read from {@code MYLE_API_KEY} and the base URL from {@code MYLE_BASE_URL} when not given.
 */
public final class MyleClientBuilder {
    private static final Pattern DATE = Pattern.compile("\\d{4}-\\d{2}-\\d{2}");

    private String apiKey;
    private String apiVersion = MyleClient.API_VERSION;
    private String baseUrl;
    private int maxRetries = HttpCore.DEFAULT_MAX_RETRIES;
    private Duration timeout = HttpCore.DEFAULT_TIMEOUT;
    private String acceptLanguage;
    private final Map<String, String> defaultHeaders = new LinkedHashMap<>();
    private Consumer<DeprecationNotice> onDeprecation = HttpCore::logDeprecation;
    private String myleClient;
    private HttpClient httpClient;
    private Function<String, String> environment = System::getenv;

    MyleClientBuilder() {}

    /**
     * An API key, of a user or of an organization (opaque: never parsed); {@code MYLE_API_KEY} by default.
     *
     * @param apiKey the key
     * @return this builder
     */
    public MyleClientBuilder apiKey(String apiKey) {
        this.apiKey = apiKey;
        return this;
    }

    /**
     * The {@code Myle-API-Version} to send ({@code YYYY-MM-DD}); this SDK's ({@link MyleClient#API_VERSION}) by
     * default, so an API change never changes what this code receives.
     *
     * @param apiVersion the contract date
     * @return this builder
     */
    public MyleClientBuilder apiVersion(String apiVersion) {
        this.apiVersion = apiVersion;
        return this;
    }

    /**
     * The API's URL; {@code MYLE_BASE_URL}, else {@code https://api.myleapp.fr}.
     *
     * @param baseUrl the URL
     * @return this builder
     */
    public MyleClientBuilder baseUrl(String baseUrl) {
        this.baseUrl = baseUrl;
        return this;
    }

    /**
     * How many times a failed call is retried (network errors, 429, 5xx when safe to repeat); 2 by default.
     *
     * @param maxRetries the retries, 0 for none
     * @return this builder
     */
    public MyleClientBuilder maxRetries(int maxRetries) {
        if (maxRetries < 0) {
            throw new IllegalArgumentException("maxRetries must be positive or 0");
        }
        this.maxRetries = maxRetries;
        return this;
    }

    /**
     * The timeout of each attempt (connection, request and the whole answer); 60 s by default,
     * {@link Duration#ZERO} for none.
     *
     * @param timeout the timeout
     * @return this builder
     */
    public MyleClientBuilder timeout(Duration timeout) {
        this.timeout = timeout;
        return this;
    }

    /**
     * The language of error messages: {@code fr} or {@code en} (the API's default).
     *
     * @param acceptLanguage the language
     * @return this builder
     */
    public MyleClientBuilder acceptLanguage(String acceptLanguage) {
        this.acceptLanguage = acceptLanguage;
        return this;
    }

    /**
     * A header sent with every request.
     *
     * @param name the header's name
     * @param value its value
     * @return this builder
     */
    public MyleClientBuilder defaultHeader(String name, String value) {
        this.defaultHeaders.put(name, value);
        return this;
    }

    /**
     * Called once per operation and client when the API answers with an older behavior ({@code Deprecation},
     * {@code Sunset} headers); by default a warning through {@code System.Logger} {@code fr.myleapp.myle};
     * {@code null} to stay silent.
     *
     * @param onDeprecation the callback, or {@code null}
     * @return this builder
     */
    public MyleClientBuilder onDeprecation(Consumer<DeprecationNotice> onDeprecation) {
        this.onDeprecation = onDeprecation;
        return this;
    }

    /**
     * The {@code Myle-Client} header ({@code <platform>/<version>}); {@code sdk-java/<version>} by default. A program
     * built on the SDK replaces it with its own name rather than appending.
     *
     * @param myleClient the header's value
     * @return this builder
     */
    public MyleClientBuilder myleClient(String myleClient) {
        this.myleClient = myleClient;
        return this;
    }

    /**
     * An {@link HttpClient} of yours (a proxy, an executor, TLS settings); one with a 10 s connect timeout by default.
     *
     * @param httpClient the HTTP client
     * @return this builder
     */
    public MyleClientBuilder httpClient(HttpClient httpClient) {
        this.httpClient = httpClient;
        return this;
    }

    /** Where {@code MYLE_API_KEY} and {@code MYLE_BASE_URL} are read (the tests replace the environment). */
    MyleClientBuilder environment(Function<String, String> environment) {
        this.environment = environment;
        return this;
    }

    /**
     * The client.
     *
     * @return the client
     * @throws MyleException when {@code apiVersion} is not a date
     */
    public MyleClient build() {
        if (apiVersion == null || !DATE.matcher(apiVersion).matches()) {
            throw new MyleException("apiVersion must be a date, YYYY-MM-DD: " + apiVersion);
        }
        String key = apiKey != null && !apiKey.isEmpty() ? apiKey : blankToNull(environment.apply("MYLE_API_KEY"));
        String url = baseUrl != null ? baseUrl : blankToNull(environment.apply("MYLE_BASE_URL"));
        HttpClient http = httpClient != null
                ? httpClient
                : HttpClient.newBuilder().connectTimeout(Duration.ofSeconds(10)).build();
        return new MyleClient(new HttpCore(
                key,
                apiVersion,
                url != null ? url : HttpCore.DEFAULT_BASE_URL,
                maxRetries,
                timeout,
                acceptLanguage,
                defaultHeaders,
                onDeprecation,
                myleClient != null ? myleClient : "sdk-java/" + MyleClient.VERSION,
                http,
                ErrorCodes::of));
    }

    private static String blankToNull(String s) {
        return s == null || s.isBlank() ? null : s;
    }
}
