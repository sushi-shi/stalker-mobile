package javax.microedition.lcdui;
import javax.microedition.midlet.MIDlet;
public final class Display {
    public static Display getDisplay(MIDlet midlet) { return new Display(); }
    public void setCurrent(Displayable displayable) {}
    public boolean vibrate(int duration) { return false; }
}
