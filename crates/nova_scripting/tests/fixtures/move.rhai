let updates = 0;
log_info("loaded");

fn on_start() {
    let position = get_position();
    set_position(position[0] + 1.0, position[1] - 1.0);
    log_warn("started");
}

fn on_update(dt) {
    updates += 1;
    let position = get_position();
    let scale = get_scale();
    set_position(position[0] + dt * to_float(updates), position[1]);
    set_rotation(get_rotation() + dt);
    set_scale(scale[0] * 2.0, scale[1] * 0.5);
    log_error("updated");
}
