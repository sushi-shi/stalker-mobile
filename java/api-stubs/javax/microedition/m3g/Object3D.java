package javax.microedition.m3g;
// Recording stub. `Loader.load` really parses the shipped `.m3g` containers and
// `find`/`duplicate` really walk the resulting graph, because the recovered
// level-load path is built entirely out of those two calls: every character is
// a duplicate of twelve meshes pulled out of `pers.m3g` by user ID, and every
// placed light is a duplicate out of `Lights.m3g`. A no-op stub would make
// `loadLocation` a null dereference rather than a scene.
public class Object3D {
    /// Off by default.
    //
    // Every oracle scenario written before the level-load path ran against
    // declaration-only M3G stubs: `Loader.load` returned an empty array and
    // `Appearance.getTexture` returned null, so `loadLocation` died in
    // `loadEnemyCharacterModel` and `createSprite` died on the first
    // `getTexture(0).getImage()`. Their recorded expectations encode those
    // early exits. Materialising the scene changes how far such a run gets, so
    // it is opt-in: the `level-load` scenario sets this and nothing else does.
    public static boolean liveScene;

    public int userId;
    public int animationTrackCount;
    /** The last `world time` passed to `animate`; recorded, not evaluated. */
    public int animateTime;

    public Object3D find(int userId) { return this.userId == userId ? this : null; }
    public Object3D duplicate() { return this; }
    public int getUserID() { return userId; }
    public void setUserID(int userId) { this.userId = userId; }
    public int animate(int worldTime) { this.animateTime = worldTime; return 0; }
    public int getAnimationTrackCount() { return animationTrackCount; }

    protected void copyObject3DInto(Object3D copy) {
        copy.userId = this.userId;
        copy.animationTrackCount = this.animationTrackCount;
        copy.animateTime = this.animateTime;
    }
}
