#version 450
layout(set=0, binding=0) uniform sampler2D tex0;
layout(location=0) out vec4 out_color;
void main() { out_color = texture(tex0, vec2(0.5, 0.5)); }
