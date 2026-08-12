package javax.microedition.m3g;
import java.util.Vector;
// Recording stub. The composed orientation quaternion needs sin/cos, and two
// runtimes that agree to within one ulp there still produce different bits, so
// the *arguments* of every orientation call are recorded instead: they are
// exact, and the ordered sequence determines the pose completely.
public class Node extends Object3D {
    public boolean renderingEnabled = true;
    public float translationX;
    public float translationY;
    public float translationZ;
    public float scaleX = 1.0f;
    public float scaleY = 1.0f;
    public float scaleZ = 1.0f;
    /** float[]{kind, angle, x, y, z}; kind 0=set, 1=pre, 2=post. */
    public Vector orientationOps = new Vector();
    /**
     * The composed orientation, in JSR-184's (x, y, z, w) order.
     *
     * Recording the operation arguments alone is not enough: the port composes
     * a quaternion from them, and if this side does not compose one too, that
     * arithmetic is compared against nothing. It was -- treating the angle as
     * radians rather than degrees, a factor of 57.3 on every node orientation
     * in the game, left all 24 oracle scenarios reporting zero differences.
     */
    public float[] orientation = {0.0f, 0.0f, 0.0f, 1.0f};

    /**
     * Axis-angle to quaternion, per JSR-184: the axis is normalised and the
     * angle is in **degrees**, halved for the quaternion's half-angle form.
     */
    private static float[] axisAngleToQuaternion(float angle, float x, float y, float z) {
        float lengthSquared = x * x + y * y + z * z;
        if (lengthSquared == 0.0f) {
            return new float[]{0.0f, 0.0f, 0.0f, 1.0f};
        }
        float length = (float) Math.sqrt(lengthSquared);
        float half = angle * ((float) Math.PI / 360.0f);
        float sine = (float) Math.sin(half);
        return new float[]{
            x / length * sine,
            y / length * sine,
            z / length * sine,
            (float) Math.cos(half),
        };
    }

    /** Hamilton product, (x, y, z, w) order. */
    private static float[] multiplyQuaternions(float[] left, float[] right) {
        return new float[]{
            left[3] * right[0] + left[0] * right[3] + left[1] * right[2] - left[2] * right[1],
            left[3] * right[1] - left[0] * right[2] + left[1] * right[3] + left[2] * right[0],
            left[3] * right[2] + left[0] * right[1] - left[1] * right[0] + left[2] * right[3],
            left[3] * right[3] - left[0] * right[0] - left[1] * right[1] - left[2] * right[2],
        };
    }
    public Group parent;

    public void setTranslation(float x, float y, float z) {
        translationX = x; translationY = y; translationZ = z;
    }
    public void translate(float x, float y, float z) {
        translationX += x; translationY += y; translationZ += z;
    }
    public void setScale(float x, float y, float z) {
        scaleX = x; scaleY = y; scaleZ = z;
    }
    public void getScale(float[] scale) {
        scale[0] = scaleX; scale[1] = scaleY; scale[2] = scaleZ;
    }
    public void scale(float x, float y, float z) {
        scaleX *= x; scaleY *= y; scaleZ *= z;
    }
    public void setOrientation(float angle, float x, float y, float z) {
        orientation = axisAngleToQuaternion(angle, x, y, z);
        orientationOps.removeAllElements();
        orientationOps.addElement(new float[]{0.0f, angle, x, y, z});
    }
    public void preRotate(float angle, float x, float y, float z) {
        // Applied *before* whatever is already there.
        orientation = multiplyQuaternions(axisAngleToQuaternion(angle, x, y, z), orientation);
        orientationOps.addElement(new float[]{1.0f, angle, x, y, z});
    }
    public void postRotate(float angle, float x, float y, float z) {
        orientation = multiplyQuaternions(orientation, axisAngleToQuaternion(angle, x, y, z));
        orientationOps.addElement(new float[]{2.0f, angle, x, y, z});
    }
    public void rotate(float angle, float x, float y, float z) {
        postRotate(angle, x, y, z);
    }
    public void setTransform(Transform transform) {}
    public void getTransform(Transform transform) {}
    public void getCompositeTransform(Transform transform) {}
    public void setRenderingEnable(boolean enabled) { this.renderingEnabled = enabled; }
    public boolean isRenderingEnabled() { return this.renderingEnabled; }
    public void setAlphaFactor(float alpha) {}
    public void setScope(int scope) {}
    public boolean getTransformTo(Node target, Transform transform) { return false; }

    protected void copyNodeInto(Node copy) {
        copyObject3DInto(copy);
        copy.renderingEnabled = this.renderingEnabled;
        copy.translationX = this.translationX;
        copy.translationY = this.translationY;
        copy.translationZ = this.translationZ;
        copy.scaleX = this.scaleX;
        copy.scaleY = this.scaleY;
        copy.scaleZ = this.scaleZ;
        copy.orientation = new float[]{orientation[0], orientation[1],
                orientation[2], orientation[3]};
        copy.orientationOps = new Vector();
        for (int index = 0; index < this.orientationOps.size(); index++) {
            copy.orientationOps.addElement(this.orientationOps.elementAt(index));
        }
    }

    /** Test hook: a structural, identity-free rendering of a scene graph. */
    public static String digest(Node root) {
        StringBuffer out = new StringBuffer();
        if (root != null) {
            write(root, 0, out);
        }
        return out.toString();
    }

    /**
     * Test hook: the *geometry* every mesh in the graph carries.
     *
     * `digest` describes nodes -- where they are, what they are, what state
     * they draw under. It says nothing about vertices or indices, which is
     * exactly why it could not see a loader that built correctly placed,
     * correctly parented, correctly textured meshes with no geometry in them
     * at all. This walks the same tree and reports what a rasteriser would
     * actually be handed: the resolved vertex buffer, its scale and bias, and
     * every submesh's index run.
     *
     * Component data is folded into an FNV-1a 32-bit hash rather than printed:
     * the corpus carries thousands of shorts per level, and a hash mismatch
     * plus the exact counts beside it locates a divergence well enough, while
     * `stalker-me`'s own differential test compares the values one by one.
     */
    public static String geometryDigest(Node root) {
        StringBuffer out = new StringBuffer();
        if (root != null) {
            writeGeometry(root, 0, out);
        }
        return out.toString();
    }

    private static final int FNV_OFFSET = 0x811c9dc5;
    private static final int FNV_PRIME = 16777619;

    /** FNV-1a over each value's four little-endian bytes. */
    private static int hashInts(int[] values, int count) {
        int hash = FNV_OFFSET;
        for (int index = 0; index < count; index++) {
            int value = values[index];
            for (int shift = 0; shift < 32; shift += 8) {
                hash = (hash ^ ((value >> shift) & 0xff)) * FNV_PRIME;
            }
        }
        return hash;
    }

    private static int hashShorts(short[] values) {
        int hash = FNV_OFFSET;
        for (int index = 0; index < values.length; index++) {
            int value = values[index];
            for (int shift = 0; shift < 32; shift += 8) {
                hash = (hash ^ ((value >> shift) & 0xff)) * FNV_PRIME;
            }
        }
        return hash;
    }

    private static String arrayDigest(VertexArray array) {
        if (array == null) { return "-"; }
        return array.vertexCount + "/" + array.componentCount + "/" + array.componentSize
                + "/" + hashShorts(array.components);
    }

    private static void writeGeometry(Node node, int depth, StringBuffer out) {
        if (node instanceof Mesh) {
            Mesh mesh = (Mesh) node;
            out.append(depth).append("|u").append(node.userId);
            VertexBuffer buffer = mesh.vertices;
            if (buffer == null) {
                out.append("|nobuffer");
            } else {
                out.append("|p").append(arrayDigest(buffer.positions))
                   .append("|ps").append(bits(buffer.positionScale))
                   .append("|pb").append(bits(buffer.positionBias[0])).append(',')
                   .append(bits(buffer.positionBias[1])).append(',')
                   .append(bits(buffer.positionBias[2]))
                   .append("|n").append(arrayDigest(buffer.normals))
                   .append("|c").append(arrayDigest(buffer.colors))
                   .append("|dc").append(buffer.defaultColor);
                for (int unit = 0; unit < buffer.texCoords.length; unit++) {
                    out.append("|t").append(unit).append(arrayDigest(buffer.texCoords[unit]));
                    if (buffer.texCoords[unit] != null) {
                        out.append('@').append(bits(buffer.texCoordScale[unit])).append(',')
                           .append(bits(buffer.texCoordBias[unit][0])).append(',')
                           .append(bits(buffer.texCoordBias[unit][1])).append(',')
                           .append(bits(buffer.texCoordBias[unit][2]));
                    }
                }
            }
            out.append("|sub").append(mesh.submeshes.length);
            for (int index = 0; index < mesh.submeshes.length; index++) {
                IndexBuffer submesh = mesh.submeshes[index];
                if (!(submesh instanceof TriangleStripArray)) {
                    out.append("|i-");
                    continue;
                }
                TriangleStripArray strip = (TriangleStripArray) submesh;
                out.append("|i").append(strip.indices.length).append('/')
                   .append(strip.stripLengths.length).append('/')
                   .append(hashInts(strip.indices, strip.indices.length)).append('/')
                   .append(hashInts(strip.stripLengths, strip.stripLengths.length));
            }
            out.append(';');
        }
        if (node instanceof Group) {
            Group group = (Group) node;
            for (int index = 0; index < group.children.size(); index++) {
                writeGeometry((Node) group.children.elementAt(index), depth + 1, out);
            }
        }
    }

    private static String kindOf(Node node) {
        if (node instanceof World) { return "World"; }
        if (node instanceof Group) { return "Group"; }
        if (node instanceof Camera) { return "Camera"; }
        if (node instanceof Light) { return "Light"; }
        if (node instanceof Mesh) { return "Mesh"; }
        if (node instanceof Sprite3D) { return "Sprite3D"; }
        return "Node";
    }

    private static String bits(float value) {
        return Integer.toString(Float.floatToRawIntBits(value));
    }

    private static String textureLabel(Appearance appearance) {
        if (appearance == null || appearance.textures[0] == null) { return "none"; }
        Image2D image = appearance.textures[0].getImage();
        return image == null ? "none" : image.label;
    }

    /**
     * A composed float, quantised to 2^-20.
     *
     * Every other float in this dump is compared as raw IEEE bits, and should
     * be: the game's own trigonometry is lookup-table based and therefore
     * exactly reproducible. This one is not. `Node.setOrientation` is JSR-184
     * platform code, so the quaternion goes through `Math.sin`/`Math.cos`, and
     * HotSpot's and Rust's differ by one unit in the last place -- an observed,
     * measured 1-ULP gap, not a defect in either.
     *
     * Quantising is the alternative to not comparing at all, which is what let
     * a factor-of-57.3 radians-versus-degrees error pass every gate. The
     * tolerance is ~1e-6: four decimal orders coarser than the noise it
     * absorbs, and many orders finer than any real mistake.
     */
    private static long quantized(float value) {
        return (long) Math.floor((double) value * 1048576.0 + 0.5);
    }

    private static void write(Node node, int depth, StringBuffer out) {
        out.append(depth).append('|').append(kindOf(node));
        out.append("|u").append(node.userId);
        out.append("|r").append(node.renderingEnabled);
        out.append("|t").append(bits(node.translationX)).append(',')
           .append(bits(node.translationY)).append(',').append(bits(node.translationZ));
        out.append("|s").append(bits(node.scaleX)).append(',')
           .append(bits(node.scaleY)).append(',').append(bits(node.scaleZ));
        out.append("|q").append(quantized(node.orientation[0])).append(',')
           .append(quantized(node.orientation[1])).append(',')
           .append(quantized(node.orientation[2])).append(',')
           .append(quantized(node.orientation[3]));
        out.append("|o").append(node.orientationOps.size());
        for (int index = 0; index < node.orientationOps.size(); index++) {
            float[] operation = (float[]) node.orientationOps.elementAt(index);
            out.append(':').append((int) operation[0])
               .append(bits(operation[1])).append(',')
               .append(bits(operation[2])).append(',')
               .append(bits(operation[3])).append(',')
               .append(bits(operation[4]));
        }
        if (node instanceof Mesh) {
            Mesh mesh = (Mesh) node;
            out.append("|sub").append(mesh.appearances.length);
            for (int index = 0; index < mesh.appearances.length; index++) {
                Appearance appearance = mesh.appearances[index];
                if (appearance == null) {
                    out.append("|a-");
                } else {
                    int blending = appearance.compositingMode == null
                            ? -1 : appearance.compositingMode.blending;
                    float threshold = appearance.compositingMode == null
                            ? 0.0f : appearance.compositingMode.alphaThreshold;
                    int culling = appearance.polygonMode == null
                            ? -1 : appearance.polygonMode.culling;
                    boolean twoSided = appearance.polygonMode != null
                            && appearance.polygonMode.twoSidedLightingEnabled;
                    int emissive = appearance.material == null
                            ? 0 : appearance.material.emissiveColor;
                    out.append("|a").append(textureLabel(appearance)).append('/')
                       .append(blending).append('/').append(bits(threshold)).append('/')
                       .append(culling).append('/').append(twoSided).append('/')
                       .append(emissive);
                }
            }
        } else if (node instanceof Sprite3D) {
            Sprite3D sprite = (Sprite3D) node;
            int blending = sprite.appearance == null || sprite.appearance.compositingMode == null
                    ? -1 : sprite.appearance.compositingMode.blending;
            out.append("|sprite").append(textureLabel(sprite.appearance)).append('/')
               .append(blending).append('/').append(sprite.scaled).append('/')
               .append(sprite.cropX).append('/').append(sprite.cropY).append('/')
               .append(sprite.cropWidth).append('/').append(sprite.cropHeight);
        } else if (node instanceof Light) {
            Light light = (Light) node;
            out.append("|light").append(light.mode).append('/')
               .append(bits(light.intensity)).append('/').append(light.colorArgb);
        }
        if (node.animateTime != 0) {
            out.append("|anim").append(node.animateTime);
        }
        out.append(';');
        if (node instanceof Group) {
            Group group = (Group) node;
            for (int index = 0; index < group.children.size(); index++) {
                write((Node) group.children.elementAt(index), depth + 1, out);
            }
        }
    }
}
