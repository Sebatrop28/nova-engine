const SPEED = 160.0;

fn on_update(dt) {
    let p = get_position();
    let x = p[0] + get_axis("move_left", "move_right") * global::SPEED * dt;
    let y = p[1] + get_axis("move_down", "move_up") * global::SPEED * dt;
    set_position(max(-315.0, min(x, 315.0)), max(-185.0, min(y, 185.0)));

    if is_action_pressed("jump") {
        set_scale(1.4, 1.4);
    } else {
        set_scale(1.0, 1.0);
    }
    if is_action_just_pressed("action") {
        set_rotation(get_rotation() + 1.5707963267948966);
    }
}
