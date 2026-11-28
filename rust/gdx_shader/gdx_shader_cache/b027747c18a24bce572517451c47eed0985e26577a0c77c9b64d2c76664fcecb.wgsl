struct FragmentOutput {
    @location(0) fragColor: vec4<f32>,
}

var<private> fragColor: vec4<f32>;

fn main_1() {
    fragColor = vec4<f32>(1f, 0f, 0f, 1f);
    return;
}

@fragment 
fn main() -> FragmentOutput {
    main_1();
    let _e3 = fragColor;
    return FragmentOutput(_e3);
}
