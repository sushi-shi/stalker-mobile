package javax.microedition.m3g;
import java.util.Vector;
// Recording stub. `addChild` re-parents rather than throwing: the recovered
// code re-adds meshes it has already removed, and the port's arena does the
// same, so the two agree on membership.
public class Group extends Node {
    public Vector children = new Vector();

    public void addChild(Node child) {
        if (child == null) { return; }
        if (child.parent != null) { child.parent.removeChild(child); }
        children.addElement(child);
        child.parent = this;
    }
    public void removeChild(Node child) {
        if (child == null) { return; }
        if (children.removeElement(child)) { child.parent = null; }
    }
    public Node getChild(int index) { return (Node) children.elementAt(index); }
    public int getChildCount() { return children.size(); }

    public Object3D find(int userId) {
        if (this.userId == userId) { return this; }
        for (int index = 0; index < children.size(); index++) {
            Object3D found = ((Node) children.elementAt(index)).find(userId);
            if (found != null) { return found; }
        }
        return null;
    }

    public Object3D duplicate() {
        Group copy = new Group();
        copyGroupInto(copy);
        return copy;
    }

    protected void copyGroupInto(Group copy) {
        copyNodeInto(copy);
        copy.children = new Vector();
        for (int index = 0; index < children.size(); index++) {
            Node child = (Node) ((Node) children.elementAt(index)).duplicate();
            copy.children.addElement(child);
            child.parent = copy;
        }
    }
}
