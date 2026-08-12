package defpackage;

import javax.microedition.lcdui.Graphics;

/* JADX INFO: renamed from: j */
/* JADX INFO: loaded from: Stalker_ru_nokn70.jar:j.class */
public interface Screen {
    /* JADX INFO: renamed from: a */
    void initialize();

    /* JADX INFO: renamed from: a */
    void render(Graphics graphics);

    /* JADX INFO: renamed from: a */
    void keyPressed(int i);

    /* JADX INFO: renamed from: a */
    boolean activate(byte b);
}
