// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleEnum.java: edit the template.
package fr.myleapp.myle;

import java.util.Objects;

/**
 * The base of the open enums of the API ({@code ArticleStatus}, {@code BarcodeFormat}…). Each has a constant per value
 * this SDK knows; a value the API added since is kept too ({@link #isKnown()} is then {@code false}), so a newer
 * API never breaks this code. Compare with {@code equals} or switch on {@link #value()}:
 *
 * <pre>{@code
 * switch (invoice.status().value()) {
 *     case "PAID" -> archive(invoice);
 *     case "DRAFT" -> remind(invoice);
 *     default -> {} // UNPAID…, and the statuses added after this SDK
 * }
 * }</pre>
 */
public abstract class MyleEnum {
    private final String value;
    private final boolean known;

    /**
     * An enum value.
     *
     * @param value the value as the wire spells it
     * @param known whether this SDK declares it
     */
    protected MyleEnum(String value, boolean known) {
        this.value = Objects.requireNonNull(value, "value");
        this.known = known;
    }

    /**
     * The value as the wire spells it: {@code ACTIVE}, {@code -updatedAt}.
     *
     * @return the value
     */
    public final String value() {
        return value;
    }

    /**
     * Whether this SDK declares the value (a constant of the class); {@code false} for a value the API added since.
     *
     * @return whether it is known
     */
    public final boolean isKnown() {
        return known;
    }

    @Override
    public final boolean equals(Object other) {
        return other != null && other.getClass() == getClass() && ((MyleEnum) other).value.equals(value);
    }

    @Override
    public final int hashCode() {
        return value.hashCode();
    }

    @Override
    public final String toString() {
        return value;
    }
}
