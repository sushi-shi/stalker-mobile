package org.stalkermobile.preserved;

import javax.microedition.lcdui.Graphics;

/**
 * Common screen contract with an identical normalized shape in all four engine lineages.
 *
 * <p>Recovered from M3G/custom-general/custom-SE {@code j} and custom-low
 * {@code h}. Provenance and class hashes are in {@code java/reconstruction/symbols.toml}.
 * These names describe recovered behavior and are not claimed as Qplaze's
 * original identifiers.</p>
 */
public interface Screen {
    /** Initializes resources after the application has constructed its screens. */
    void initialize();

    /** Draws the active screen from the Java ME Canvas paint callback. */
    void render(Graphics graphics);

    /** Handles the raw or Canvas-normalized key code dispatched by GameCanvas. */
    void keyPressed(int keyCode);

    /** Prepares a screen transition and returns whether it may become active. */
    boolean activate(byte context);
}
