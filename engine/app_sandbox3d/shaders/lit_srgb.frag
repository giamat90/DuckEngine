#version 450
// Lit mesh fragment shader for sRGB pictures (card 9-25), the linear twin of lit.frag. The texture
// is of format Rgba8Srgb, so the device returns linear light when it is sampled; the object colour
// and the light block are given in linear light too. The result is lit in linear light and written
// as an sRGB code (the curve of render::srgb), because the targets are plain 8-bit formats.
layout(set = 0, binding = 1) uniform Light {
    vec4 to_light;
    vec4 light_colour;
    vec4 ambient;
};
layout(set = 0, binding = 0) uniform sampler2D tex;
layout(location = 0) in vec3 v_normal;
layout(location = 1) in vec2 v_uv;
layout(location = 2) in vec4 v_colour;
layout(location = 0) out vec4 out_color;

// Linear light to an sRGB code, per channel, clamped to 0..1.
vec3 to_srgb(vec3 linear) {
    vec3 c = clamp(linear, 0.0, 1.0);
    vec3 curve = 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055;
    vec3 straight = c * 12.92;
    return mix(curve, straight, lessThanEqual(c, vec3(0.0031308)));
}

void main() {
    vec3 n = normalize(v_normal);
    float diffuse = max(dot(n, to_light.xyz), 0.0);
    vec3 lit = ambient.rgb + light_colour.rgb * diffuse;
    vec4 base = texture(tex, v_uv) * v_colour;
    out_color = vec4(to_srgb(base.rgb * lit), base.a);
}
