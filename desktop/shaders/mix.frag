#version 440
layout(location = 0) in vec2 qt_TexCoord0;
layout(location = 0) out vec4 fragColor;
layout(std140, binding = 0) uniform buf {
    mat4 qt_Matrix;
    float qt_Opacity;
    float weight;
};
layout(binding = 1) uniform sampler2D backgroundFrame;
layout(binding = 2) uniform sampler2D foregroundFrame;
layout(binding = 3) uniform sampler2D titleFrame;

// Surfaces vidéo opaques Rec.709 et texte linéaire prémultiplié.
vec3 linear709(vec3 code) {
    return mix(code / 4.5, pow((code + 0.099) / 1.099, vec3(1.0 / 0.45)), step(vec3(0.081), code));
}
vec3 encode709(vec3 light) {
    return mix(4.5 * light, 1.099 * pow(light, vec3(0.45)) - 0.099, step(vec3(0.018), light));
}
void main() {
    vec3 bg = linear709(texture(backgroundFrame, qt_TexCoord0).rgb);
    vec3 fg = linear709(texture(foregroundFrame, qt_TexCoord0).rgb);
    vec4 title = texture(titleFrame, qt_TexCoord0);
    vec3 linear = title.rgb + (1.0 - title.a) * mix(bg, fg, weight);
    fragColor = vec4(encode709(clamp(linear, 0.0, 1.0)), 1.0) * qt_Opacity;
}
