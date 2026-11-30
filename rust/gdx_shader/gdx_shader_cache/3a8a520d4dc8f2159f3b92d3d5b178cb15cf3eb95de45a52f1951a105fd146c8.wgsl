struct PC {
    mvp: mat4x4<f32>,
}

struct VertexOutput {
    @builtin(position) gl_Position: vec4<f32>,
}

var<private> vertex_1: vec3<f32>;
var<immediate> pc: PC;
var<private> gl_Position: vec4<f32>;

fn main_1() {
    let _e5 = pc;
    let _e7 = vertex_1;
    gl_Position = (_e5.mvp * vec4<f32>(_e7.x, _e7.y, _e7.z, 1f));
    return;
}

@vertex 
fn main(@location(0) vertex: vec3<f32>) -> VertexOutput {
    vertex_1 = vertex;
    main_1();
    let _e8 = gl_Position;
    return VertexOutput(_e8);
}
