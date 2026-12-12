#version 450
layout(push_constant) uniform PC { vec2 offset; } pc;
layout(location=0) in vec2 in_pos;
layout(location=0) out vec3 v_color;
void main() {
    vec2 p = in_pos + pc.offset;
    gl_Position = vec4(p, 0.0, 1.0);
    v_color = vec3(p * 0.5 + 0.5, 0.5);
}
