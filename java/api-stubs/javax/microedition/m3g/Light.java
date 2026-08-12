package javax.microedition.m3g;
public class Light extends Node {
    public int mode = 129;
    public int colorArgb = 0x00FFFFFF;
    public float intensity = 1.0f;
    public float spotAngle = 45.0f;
    public float spotExponent;
    public float attenuationConstant = 1.0f;
    public float attenuationLinear;
    public float attenuationQuadratic;

    public void setMode(int mode) { this.mode = mode; }
    public void setColor(int color) { this.colorArgb = color; }
    public void setIntensity(float intensity) { this.intensity = intensity; }
    public void setSpotAngle(float angle) { this.spotAngle = angle; }
    public void setSpotExponent(float exponent) { this.spotExponent = exponent; }
    public void setAttenuation(float constant, float linear, float quadratic) {
        attenuationConstant = constant;
        attenuationLinear = linear;
        attenuationQuadratic = quadratic;
    }
    public Object3D duplicate() {
        Light copy = new Light();
        copyNodeInto(copy);
        copy.mode = mode;
        copy.colorArgb = colorArgb;
        copy.intensity = intensity;
        copy.spotAngle = spotAngle;
        copy.spotExponent = spotExponent;
        copy.attenuationConstant = attenuationConstant;
        copy.attenuationLinear = attenuationLinear;
        copy.attenuationQuadratic = attenuationQuadratic;
        return copy;
    }
}
