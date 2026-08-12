package defpackage;

import java.io.PrintStream;
import java.lang.reflect.Array;
import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.util.Arrays;
import java.util.Comparator;

/**
 * Deterministic serialiser for recovered game state, the retail half of the
 * retail-versus-candidate comparison.
 *
 * <p>Every static field of a recovered class is emitted by reflection, so a
 * scenario does not need hand-written dump code and cannot silently omit a
 * field: adding a field to the reconstruction automatically widens the
 * comparison. The Rust port emits the identical format from its
 * transliteration, and the two files are compared byte for byte.</p>
 *
 * <h2>Format</h2>
 * One line per field, {@code Class.field=value}, with fields sorted by name so
 * both sides agree without depending on JVM reflection order.
 *
 * <ul>
 *   <li>integers and booleans: decimal, {@code true}/{@code false}</li>
 *   <li>floats and doubles: <em>raw IEEE bits</em> in decimal, never a decimal
 *       expansion. Java and Rust format floats differently, and a formatting
 *       difference would masquerade as a value difference; bits are exact and
 *       distinguish {@code -0.0} from {@code 0.0} and every NaN payload.</li>
 *   <li>arrays: {@code len:a,b,c}, nested arrays recurse inside {@code [..]}</li>
 *   <li>{@code null}: the literal {@code null}</li>
 *   <li>object references that are not arrays or strings: {@code <ref>} plus
 *       whether they are null, since their identity is not comparable across
 *       implementations</li>
 * </ul>
 */
public final class OracleDump {

    private OracleDump() {
    }

    /** Dumps every static field of each class, in class order then field name. */
    public static void dumpClasses(PrintStream out, Class<?>... types) {
        for (Class<?> type : types) {
            dumpClass(out, type);
        }
    }

    public static void dumpClass(PrintStream out, Class<?> type) {
        Field[] fields = type.getDeclaredFields();
        Arrays.sort(fields, Comparator.comparing(Field::getName));
        for (Field field : fields) {
            if (!Modifier.isStatic(field.getModifiers())) {
                continue;
            }
            if (field.isSynthetic()) {
                continue;
            }
            field.setAccessible(true);
            Object value;
            try {
                value = field.get(null);
            } catch (IllegalAccessException error) {
                continue;
            }
            out.print(type.getSimpleName());
            out.print('.');
            out.print(field.getName());
            out.print('=');
            out.println(encode(value, field.getType()));
        }
    }

    /** Dumps one explicitly named value, for derived quantities. */
    public static void value(PrintStream out, String name, Object value) {
        out.print(name);
        out.print('=');
        out.println(encode(value, value == null ? Object.class : value.getClass()));
    }

    private static String encode(Object value, Class<?> declaredType) {
        if (value == null) {
            return "null";
        }
        if (declaredType == Float.TYPE || value instanceof Float) {
            return Integer.toString(Float.floatToRawIntBits((Float) value));
        }
        if (declaredType == Double.TYPE || value instanceof Double) {
            return Long.toString(Double.doubleToRawLongBits((Double) value));
        }
        if (value instanceof Boolean || value instanceof Byte || value instanceof Short
                || value instanceof Integer || value instanceof Long
                || value instanceof Character) {
            return value.toString();
        }
        if (value instanceof String) {
            return "\"" + value + "\"";
        }
        Class<?> type = value.getClass();
        if (type.isArray()) {
            return encodeArray(value);
        }
        // A reference whose identity **is** a name gets the name.
        //
        // `<ref>` for everything meant only null-ness was compared, so loading
        // the wrong PNG into every UI slot -- the splash, the menu, every
        // background -- passed all 24 scenarios. `Image` already carries the
        // resource path it was created from; nothing was asking for it.
        if (value instanceof javax.microedition.lcdui.Image) {
            return "\"" + javax.microedition.lcdui.Image
                    .identify((javax.microedition.lcdui.Image) value) + "\"";
        }
        return "<ref>";
    }

    private static String encodeArray(Object array) {
        int length = Array.getLength(array);
        Class<?> component = array.getClass().getComponentType();

        StringBuilder builder = new StringBuilder();
        builder.append(length).append(':');

        if (component == Float.TYPE) {
            float[] values = (float[]) array;
            for (int index = 0; index < length; index++) {
                if (index > 0) {
                    builder.append(',');
                }
                builder.append(Float.floatToRawIntBits(values[index]));
            }
            return builder.toString();
        }
        if (component == Double.TYPE) {
            double[] values = (double[]) array;
            for (int index = 0; index < length; index++) {
                if (index > 0) {
                    builder.append(',');
                }
                builder.append(Double.doubleToRawLongBits(values[index]));
            }
            return builder.toString();
        }
        if (component.isArray() || !component.isPrimitive()) {
            for (int index = 0; index < length; index++) {
                if (index > 0) {
                    builder.append(',');
                }
                Object element = Array.get(array, index);
                builder.append('[').append(encode(element, component)).append(']');
            }
            return builder.toString();
        }

        for (int index = 0; index < length; index++) {
            if (index > 0) {
                builder.append(',');
            }
            builder.append(Array.get(array, index));
        }
        return builder.toString();
    }
}
