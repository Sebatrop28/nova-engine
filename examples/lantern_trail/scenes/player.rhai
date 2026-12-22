fn on_update(dt) {
    if get_switch("beacon_lit") {
        return;
    }
    let x_axis = get_axis("move_left", "move_right");
    let y_axis = get_axis("move_down", "move_up");
    let step = 144.0 * min(dt, 0.05);
    let speed = if x_axis != 0.0 && y_axis != 0.0 { step * 0.7071 } else { step };

    let p = get_position();
    let x = max(60.0, min(p[0] + x_axis * speed, 612.0));
    let y = max(-276.0, min(p[1] + y_axis * speed, -60.0));
    if !get_switch("in_ruins") {
        set_position(x, y);
        return;
    }

    let bank_x = if crosses_river(x, p[1]) { p[0] } else { x };
    let bank_y = if crosses_river(bank_x, y) { p[1] } else { y };
    set_position(bank_x, bank_y);
}

fn crosses_river(x, y) {
    x > 278.0 && x < 394.0 && (y > -154.0 || y < -182.0)
}
