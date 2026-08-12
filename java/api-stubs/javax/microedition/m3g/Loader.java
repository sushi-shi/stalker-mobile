package javax.microedition.m3g;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.util.Vector;
import java.util.zip.Inflater;
// Recording stub with a real container reader. The recovered load path is built
// out of `Loader.load` plus `World.find(userID)` -- every character is twelve
// meshes pulled out of `pers.m3g` by ID, every placed light one out of
// `Lights.m3g` -- so a stub that returns an empty array turns `loadLocation`
// into a null dereference instead of a scene.
//
// Every object class a `Mesh` needs in order to draw is materialised:
// `VertexArray`, `VertexBuffer`, `TriangleStripArray`, `Appearance`,
// `Material`, `CompositingMode`, `PolygonMode` and `Texture2D`, alongside the
// `Node` subclasses. Animation controllers, tracks, keyframe sequences,
// `Background` and `Fog` are framed and skipped, but their object indices are
// still consumed so that the file's internal references stay aligned.
//
// A `Texture2D` names its image through an `ExternalReference` -- the corpus
// stores no inline `Image2D` -- so the reference materialises as the `Image2D`
// a resolving loader would have produced, carrying the URI as its label.
//
// This is written from the JSR-184 file layout, deliberately *not* transcribed
// from the Rust `stalker-me` loader it is compared against: the reason this
// stub used to discard the same references the Rust one did is that both were
// written from one reading, so the oracle compared two empty scenes and
// reported success.
public final class Loader {
    private static final int TYPE_HEADER = 0;
    private static final int TYPE_APPEARANCE = 3;
    private static final int TYPE_CAMERA = 5;
    private static final int TYPE_COMPOSITING_MODE = 6;
    private static final int TYPE_POLYGON_MODE = 8;
    private static final int TYPE_GROUP = 9;
    private static final int TYPE_TRIANGLE_STRIP_ARRAY = 11;
    private static final int TYPE_LIGHT = 12;
    private static final int TYPE_MATERIAL = 13;
    private static final int TYPE_MESH = 14;
    private static final int TYPE_MORPHING_MESH = 15;
    private static final int TYPE_SKINNED_MESH = 16;
    private static final int TYPE_TEXTURE2D = 17;
    private static final int TYPE_SPRITE3D = 18;
    private static final int TYPE_VERTEX_ARRAY = 20;
    private static final int TYPE_VERTEX_BUFFER = 21;
    private static final int TYPE_WORLD = 22;
    private static final int TYPE_EXTERNAL_REFERENCE = 255;

    public static Object3D[] load(String name) throws IOException {
        if (!Object3D.liveScene) { return new Object3D[0]; }
        InputStream stream = Loader.class.getResourceAsStream(name);
        if (stream == null) { throw new IOException(name + ": no such resource"); }
        ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        byte[] chunk = new byte[4096];
        int read;
        while ((read = stream.read(chunk)) > 0) { buffer.write(chunk, 0, read); }
        stream.close();
        return load(buffer.toByteArray(), 0);
    }

    public static Object3D[] load(byte[] data, int offset) throws IOException {
        // 0xAB 'J' 'S' 'R' '1' '8' '4' 0xBB CR LF SUB LF, spelled numerically
        // because this source lives inside a Python string literal.
        byte[] signature = {(byte) 0xAB, 0x4A, 0x53, 0x52, 0x31, 0x38, 0x34, (byte) 0xBB,
                0x0D, 0x0A, 0x1A, 0x0A};
        for (int index = 0; index < signature.length; index++) {
            if (offset + index >= data.length || data[offset + index] != signature[index]) {
                throw new IOException("not an M3G file");
            }
        }
        int cursor = offset + signature.length;
        // Object index 1 is the first object in the file, which is the Header.
        Vector objects = new Vector();
        Vector childLists = new Vector();
        objects.addElement(null);
        childLists.addElement(null);

        while (cursor < data.length) {
            int compression = data[cursor] & 0xff;
            int totalLength = readInt(data, cursor + 1);
            if (totalLength < 13 || cursor + totalLength > data.length) {
                throw new IOException("bad M3G section length");
            }
            int uncompressedLength = readInt(data, cursor + 5);
            byte[] payload = new byte[totalLength - 13];
            System.arraycopy(data, cursor + 9, payload, 0, payload.length);
            byte[] plain;
            if (compression == 0) {
                plain = payload;
            } else if (compression == 1) {
                plain = new byte[uncompressedLength];
                Inflater inflater = new Inflater();
                inflater.setInput(payload);
                try {
                    int produced = 0;
                    while (produced < plain.length && !inflater.finished()) {
                        int step = inflater.inflate(plain, produced, plain.length - produced);
                        if (step == 0) { break; }
                        produced += step;
                    }
                } catch (Exception failure) {
                    throw new IOException("M3G inflate: " + failure);
                } finally {
                    inflater.end();
                }
            } else {
                throw new IOException("unknown M3G compression scheme " + compression);
            }

            int inner = 0;
            while (inner + 5 <= plain.length) {
                int typeId = plain[inner] & 0xff;
                int length = readInt(plain, inner + 1);
                int start = inner + 5;
                int end = start + length;
                if (length < 0 || end > plain.length) { throw new IOException("bad M3G object"); }
                Cursor payloadCursor = new Cursor(plain, start, end);
                // Every reference in the format points backwards, so the
                // objects decoded so far are enough to resolve this one.
                Object3D decoded = decode(typeId, payloadCursor, objects);
                objects.addElement(decoded);
                childLists.addElement(payloadCursor.children);
                inner = end;
            }
            cursor += totalLength;
        }

        // Second pass: apply the group links now that every index resolves.
        for (int index = 0; index < objects.size(); index++) {
            int[] children = (int[]) childLists.elementAt(index);
            Object3D owner = (Object3D) objects.elementAt(index);
            if (children == null || !(owner instanceof Group)) { continue; }
            for (int slot = 0; slot < children.length; slot++) {
                int reference = children[slot];
                if (reference < 0 || reference >= objects.size()) { continue; }
                Object3D child = (Object3D) objects.elementAt(reference);
                if (child instanceof Node) { ((Group) owner).addChild((Node) child); }
            }
        }

        Object3D[] out = new Object3D[objects.size()];
        objects.copyInto(out);
        return out;
    }

    private static int readInt(byte[] data, int offset) {
        return (data[offset] & 0xff) | ((data[offset + 1] & 0xff) << 8)
                | ((data[offset + 2] & 0xff) << 16) | ((data[offset + 3] & 0xff) << 24);
    }

    /** The object at one M3G index, or null for the format's null reference. */
    private static Object3D at(Vector objects, int reference) {
        if (reference <= 0 || reference >= objects.size()) { return null; }
        return (Object3D) objects.elementAt(reference);
    }

    // A reference to an object of the wrong class, or to one this stub does
    // not materialise, resolves to null rather than to a wrong object.
    private static VertexArray vertexArray(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof VertexArray ? (VertexArray) object : null;
    }
    private static VertexBuffer vertexBuffer(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof VertexBuffer ? (VertexBuffer) object : null;
    }
    private static IndexBuffer indexBuffer(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof IndexBuffer ? (IndexBuffer) object : null;
    }
    private static Appearance appearance(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof Appearance ? (Appearance) object : null;
    }
    private static Material material(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof Material ? (Material) object : null;
    }
    private static CompositingMode compositingMode(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof CompositingMode ? (CompositingMode) object : null;
    }
    private static PolygonMode polygonMode(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof PolygonMode ? (PolygonMode) object : null;
    }
    private static Texture2D texture2D(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof Texture2D ? (Texture2D) object : null;
    }
    private static Image2D image2D(Vector objects, int reference) {
        Object3D object = at(objects, reference);
        return object instanceof Image2D ? (Image2D) object : null;
    }

    private static Object3D decode(int typeId, Cursor cursor, Vector objects) throws IOException {
        if (typeId == TYPE_GROUP || typeId == TYPE_WORLD) {
            Group group = typeId == TYPE_WORLD ? new World() : new Group();
            readNode(group, cursor);
            cursor.children = cursor.references();
            if (typeId == TYPE_WORLD) { cursor.readInt(); cursor.readInt(); }
            return group;
        }
        if (typeId == TYPE_MESH || typeId == TYPE_MORPHING_MESH || typeId == TYPE_SKINNED_MESH) {
            Mesh mesh = new Mesh();
            readNode(mesh, cursor);
            mesh.vertices = vertexBuffer(objects, cursor.readInt());
            int submeshCount = cursor.readInt();
            if (submeshCount < 0 || submeshCount > 4096) { throw new IOException("bad submesh count"); }
            mesh.submeshes = new IndexBuffer[submeshCount];
            mesh.appearances = new Appearance[submeshCount];
            for (int index = 0; index < submeshCount; index++) {
                mesh.submeshes[index] = indexBuffer(objects, cursor.readInt());
                mesh.appearances[index] = appearance(objects, cursor.readInt());
            }
            // A MorphingMesh or SkinnedMesh carries further fields after this
            // point; the corpus has neither, and the payload does not have to
            // be fully consumed, so the shared prefix is read and the rest
            // left framed.
            return mesh;
        }
        if (typeId == TYPE_EXTERNAL_REFERENCE) {
            int length = 0;
            while (length < cursor.remaining() && cursor.peek(length) != 0) { length++; }
            return new Image2D(Image2D.RGBA, cursor.readString(length));
        }
        if (typeId == TYPE_VERTEX_ARRAY) {
            readObject3D(cursor);
            int componentSize = cursor.readByte();
            int componentCount = cursor.readByte();
            int encoding = cursor.readByte();
            int vertexCount = cursor.readShort();
            if (componentSize != 1 && componentSize != 2) {
                throw new IOException("M3G vertex component size " + componentSize);
            }
            if (encoding != 0 && encoding != 1) {
                throw new IOException("M3G vertex encoding " + encoding);
            }
            if (componentCount < 1) { throw new IOException("M3G vertex component count 0"); }
            VertexArray array = new VertexArray(vertexCount, componentCount, componentSize);
            // Encoding 1 stores each component as a delta from the previous
            // vertex's same component. The running total wraps at the stored
            // width, so it is masked to that width and only then reinterpreted
            // as a signed value.
            int mask = componentSize == 1 ? 0xff : 0xffff;
            int[] running = new int[componentCount];
            for (int slot = 0; slot < vertexCount * componentCount; slot++) {
                int component = slot % componentCount;
                int raw = componentSize == 1 ? cursor.readByte() : cursor.readShort();
                int value;
                if (encoding == 1) {
                    running[component] = (running[component] + raw) & mask;
                    value = running[component];
                } else {
                    value = raw;
                }
                array.components[slot] =
                        componentSize == 1 ? (short) ((byte) value) : (short) value;
            }
            return array;
        }
        if (typeId == TYPE_VERTEX_BUFFER) {
            readObject3D(cursor);
            int red = cursor.readByte();
            int green = cursor.readByte();
            int blue = cursor.readByte();
            int alpha = cursor.readByte();
            int positions = cursor.readInt();
            float[] positionBias = {cursor.readFloat(), cursor.readFloat(), cursor.readFloat()};
            float positionScale = cursor.readFloat();
            int normals = cursor.readInt();
            int colors = cursor.readInt();
            int texcoordCount = cursor.readInt();
            if (texcoordCount < 0 || texcoordCount > 2) {
                throw new IOException("M3G texture unit count " + texcoordCount);
            }
            VertexBuffer buffer = new VertexBuffer();
            buffer.setDefaultColor((alpha << 24) | (red << 16) | (green << 8) | blue);
            buffer.setPositions(vertexArray(objects, positions), positionScale, positionBias);
            buffer.setNormals(vertexArray(objects, normals));
            buffer.setColors(vertexArray(objects, colors));
            for (int unit = 0; unit < texcoordCount; unit++) {
                int array = cursor.readInt();
                float[] bias = {cursor.readFloat(), cursor.readFloat(), cursor.readFloat()};
                float scale = cursor.readFloat();
                buffer.setTexCoords(unit, vertexArray(objects, array), scale, bias);
            }
            return buffer;
        }
        if (typeId == TYPE_TRIANGLE_STRIP_ARRAY) {
            readObject3D(cursor);
            int encoding = cursor.readByte();
            // Encodings 0-2 store only the first index of an implicit
            // ascending run, which is TriangleStripArray(int, int[]); 128-130
            // store every index, which is the int[] constructor.
            int firstIndex = 0;
            int[] explicit = null;
            if (encoding == 0) {
                firstIndex = cursor.readInt();
            } else if (encoding == 1) {
                firstIndex = cursor.readByte();
            } else if (encoding == 2) {
                firstIndex = cursor.readShort();
            } else if (encoding >= 128 && encoding <= 130) {
                int count = cursor.readInt();
                if (count < 0 || count > 1048576) {
                    throw new IOException("bad M3G index count " + count);
                }
                explicit = new int[count];
                for (int index = 0; index < count; index++) {
                    if (encoding == 128) { explicit[index] = cursor.readInt(); }
                    else if (encoding == 129) { explicit[index] = cursor.readByte(); }
                    else { explicit[index] = cursor.readShort(); }
                }
            } else {
                throw new IOException("M3G triangle-strip encoding " + encoding);
            }
            int stripCount = cursor.readInt();
            if (stripCount < 0 || stripCount > 1048576) {
                throw new IOException("bad M3G strip count " + stripCount);
            }
            int[] stripLengths = new int[stripCount];
            int total = 0;
            for (int index = 0; index < stripCount; index++) {
                stripLengths[index] = cursor.readInt();
                total += Math.max(0, stripLengths[index]);
            }
            if (explicit == null) { return new TriangleStripArray(firstIndex, stripLengths); }
            if (explicit.length != total) {
                throw new IOException("M3G strip lengths total " + total
                        + " but " + explicit.length + " indices");
            }
            return new TriangleStripArray(explicit, stripLengths);
        }
        if (typeId == TYPE_APPEARANCE) {
            readObject3D(cursor);
            Appearance appearance = new Appearance();
            // `setLayer` takes a signed byte.
            appearance.layer = (byte) cursor.readByte();
            int compositing = cursor.readInt();
            cursor.readInt(); // fog
            int polygon = cursor.readInt();
            int material = cursor.readInt();
            int textureCount = cursor.readInt();
            if (textureCount < 0 || textureCount > 2) {
                throw new IOException("M3G appearance texture count " + textureCount);
            }
            for (int unit = 0; unit < textureCount; unit++) {
                appearance.setTexture(unit, texture2D(objects, cursor.readInt()));
            }
            appearance.setCompositingMode(compositingMode(objects, compositing));
            appearance.setPolygonMode(polygonMode(objects, polygon));
            appearance.setMaterial(material(objects, material));
            return appearance;
        }
        if (typeId == TYPE_COMPOSITING_MODE) {
            readObject3D(cursor);
            CompositingMode mode = new CompositingMode();
            mode.setDepthTestEnable(cursor.readByte() != 0);
            mode.setDepthWriteEnable(cursor.readByte() != 0);
            mode.setColorWriteEnable(cursor.readByte() != 0);
            mode.setAlphaWriteEnable(cursor.readByte() != 0);
            mode.setBlending(cursor.readByte());
            // The file stores the threshold over the full 0-255 byte range;
            // setAlphaThreshold takes 0.0-1.0.
            mode.setAlphaThreshold(cursor.readByte() / 255.0f);
            mode.setDepthOffset(cursor.readFloat(), cursor.readFloat());
            return mode;
        }
        if (typeId == TYPE_POLYGON_MODE) {
            readObject3D(cursor);
            PolygonMode mode = new PolygonMode();
            mode.setCulling(cursor.readByte());
            mode.setShading(cursor.readByte());
            mode.setWinding(cursor.readByte());
            mode.setTwoSidedLightingEnable(cursor.readByte() != 0);
            mode.localCameraLightingEnabled = cursor.readByte() != 0;
            mode.setPerspectiveCorrectionEnable(cursor.readByte() != 0);
            return mode;
        }
        if (typeId == TYPE_MATERIAL) {
            readObject3D(cursor);
            Material material = new Material();
            material.setColor(Material.AMBIENT, cursor.readColorRgb());
            material.setColor(Material.DIFFUSE, cursor.readColorRgba());
            material.setColor(Material.EMISSIVE, cursor.readColorRgb());
            material.setColor(Material.SPECULAR, cursor.readColorRgb());
            material.setShininess(cursor.readFloat());
            material.setVertexColorTrackingEnable(cursor.readByte() != 0);
            return material;
        }
        if (typeId == TYPE_TEXTURE2D) {
            // Texture2D is a Transformable: it carries the texture matrix that
            // setTransform sets. This stub has no texture matrix, so the
            // transform is framed and dropped -- guarded on the Rust side by a
            // corpus test requiring no corpus texture to declare one.
            readObject3D(cursor);
            readTransformable(cursor, null);
            Texture2D texture = new Texture2D(image2D(objects, cursor.readInt()));
            texture.setBlendColor(cursor.readColorRgb());
            texture.setBlending(cursor.readByte());
            int wrapS = cursor.readByte();
            int wrapT = cursor.readByte();
            texture.setWrapping(wrapS, wrapT);
            int levelFilter = cursor.readByte();
            int imageFilter = cursor.readByte();
            texture.setFiltering(levelFilter, imageFilter);
            return texture;
        }
        if (typeId == TYPE_LIGHT) {
            Light light = new Light();
            readNode(light, cursor);
            light.attenuationConstant = cursor.readFloat();
            light.attenuationLinear = cursor.readFloat();
            light.attenuationQuadratic = cursor.readFloat();
            int red = cursor.readByte();
            int green = cursor.readByte();
            int blue = cursor.readByte();
            light.colorArgb = (red << 16) | (green << 8) | blue;
            light.mode = cursor.readByte();
            light.intensity = cursor.readFloat();
            light.spotAngle = cursor.readFloat();
            light.spotExponent = cursor.readFloat();
            return light;
        }
        if (typeId == TYPE_CAMERA) {
            Camera camera = new Camera();
            readNode(camera, cursor);
            return camera;
        }
        if (typeId == TYPE_SPRITE3D) {
            Sprite3D sprite = new Sprite3D();
            readNode(sprite, cursor);
            sprite.image = image2D(objects, cursor.readInt());
            sprite.appearance = appearance(objects, cursor.readInt());
            sprite.scaled = cursor.readByte() != 0;
            return sprite;
        }
        if (typeId == TYPE_HEADER) { return null; }
        return null;
    }

    /** `Object3D`, in the format's order. Returns {userID, trackCount}. */
    private static int[] readObject3D(Cursor cursor) throws IOException {
        int userId = cursor.readInt();
        int[] tracks = cursor.references();
        int parameterCount = cursor.readInt();
        if (parameterCount < 0 || parameterCount > 65536) {
            throw new IOException("bad M3G user parameter count");
        }
        for (int index = 0; index < parameterCount; index++) {
            cursor.readInt();
            int length = cursor.readInt();
            cursor.skip(length);
        }
        return new int[]{userId, tracks.length};
    }

    /**
     * `Transformable`'s two optional transforms, applied to `node` when one is
     * given. `Texture2D` is a `Transformable` that is not a `Node`, so it
     * passes null and the transform is framed and dropped.
     */
    private static void readTransformable(Cursor cursor, Node node) throws IOException {
        if (cursor.readByte() != 0) {
            float tx = cursor.readFloat();
            float ty = cursor.readFloat();
            float tz = cursor.readFloat();
            float sx = cursor.readFloat();
            float sy = cursor.readFloat();
            float sz = cursor.readFloat();
            float angle = cursor.readFloat();
            float ax = cursor.readFloat();
            float ay = cursor.readFloat();
            float az = cursor.readFloat();
            if (node != null) {
                node.setTranslation(tx, ty, tz);
                node.setScale(sx, sy, sz);
                node.setOrientation(angle, ax, ay, az);
            }
        }
        if (cursor.readByte() != 0) {
            for (int index = 0; index < 16; index++) { cursor.readFloat(); }
        }
    }

    /** `Object3D` then `Transformable` then `Node`, in the format's order. */
    private static void readNode(Node node, Cursor cursor) throws IOException {
        int[] header = readObject3D(cursor);
        node.userId = header[0];
        node.animationTrackCount = header[1];
        readTransformable(cursor, node);
        node.renderingEnabled = cursor.readByte() != 0;
        cursor.readByte();
        cursor.readByte();
        cursor.readInt();
        if (cursor.readByte() != 0) {
            cursor.readByte();
            cursor.readByte();
            cursor.readInt();
            cursor.readInt();
        }
    }

    /** A bounded little-endian cursor over one object's payload. */
    private static final class Cursor {
        private final byte[] data;
        private int offset;
        private final int end;
        int[] children;

        Cursor(byte[] data, int offset, int end) {
            this.data = data;
            this.offset = offset;
            this.end = end;
        }

        int remaining() { return end - offset; }
        int peek(int ahead) throws IOException {
            if (offset + ahead >= end) { throw new IOException("M3G object payload overran"); }
            return data[offset + ahead] & 0xff;
        }
        int readByte() throws IOException {
            if (offset >= end) { throw new IOException("M3G object payload overran"); }
            return data[offset++] & 0xff;
        }
        int readShort() throws IOException {
            if (offset + 2 > end) { throw new IOException("M3G object payload overran"); }
            int value = (data[offset] & 0xff) | ((data[offset + 1] & 0xff) << 8);
            offset += 2;
            return value;
        }
        /** `ColorRGB`: three bytes, packed the way `setColor(int)` takes them. */
        int readColorRgb() throws IOException {
            int red = readByte();
            int green = readByte();
            int blue = readByte();
            return (red << 16) | (green << 8) | blue;
        }
        /** `ColorRGBA`: four bytes stored red-first, packed as 0xAARRGGBB. */
        int readColorRgba() throws IOException {
            int red = readByte();
            int green = readByte();
            int blue = readByte();
            int alpha = readByte();
            return (alpha << 24) | (red << 16) | (green << 8) | blue;
        }
        /** `length` bytes as ASCII, then the NUL that terminated them. */
        String readString(int length) throws IOException {
            if (offset + length + 1 > end) { throw new IOException("M3G string overran"); }
            StringBuffer text = new StringBuffer();
            for (int index = 0; index < length; index++) {
                text.append((char) (data[offset + index] & 0xff));
            }
            offset += length + 1;
            return text.toString();
        }
        int readInt() throws IOException {
            if (offset + 4 > end) { throw new IOException("M3G object payload overran"); }
            int value = (data[offset] & 0xff) | ((data[offset + 1] & 0xff) << 8)
                    | ((data[offset + 2] & 0xff) << 16) | ((data[offset + 3] & 0xff) << 24);
            offset += 4;
            return value;
        }
        float readFloat() throws IOException { return Float.intBitsToFloat(readInt()); }
        void skip(int count) throws IOException {
            if (offset + count > end) { throw new IOException("M3G object payload overran"); }
            offset += count;
        }
        int[] references() throws IOException {
            int count = readInt();
            if (count < 0 || count > 65536) { throw new IOException("bad M3G reference count"); }
            int[] values = new int[count];
            for (int index = 0; index < count; index++) { values[index] = readInt(); }
            return values;
        }
    }
}
