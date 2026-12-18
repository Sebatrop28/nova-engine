const RADIUS = 140.0;
const SPEED = 1.25;
let angle = 0.0;

fn on_start() {
    set_position(global::RADIUS, 0.0);
    set_rotation(0.0);
    set_scale(1.0, 1.0);
    log_info("orbiter started");
}

fn on_update(dt) {
    angle += dt * global::SPEED;
    let x = cos(angle) * global::RADIUS;
    let y = sin(angle) * global::RADIUS;
    set_position(x, y);
    set_rotation(angle);
    let pulse = 1.0 + 0.15 * sin(angle * 2.0);
    set_scale(pulse, pulse);
}
