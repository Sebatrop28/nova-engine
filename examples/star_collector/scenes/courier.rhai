fn on_start() {
    set_state("hull", get_health());
    log_info("mission start; hull: " + to_string(to_int(get_health())));
}

fn on_update(dt) {
    if get_state("finished") != 0.0 {
        return;
    }
    if get_health() == 0.0 {
        finish("lost", -298.0);
        return;
    }

    let p = get_position();
    let grounded = p[1] <= -118.99;
    if is_action_just_pressed("jump") && grounded {
        set_state("boost", 0.24);
    }
    let boost = get_state("boost");
    let lift = min(dt, boost);
    set_state("boost", boost - lift);
    let x = p[0] + get_axis("move_left", "move_right") * 216.0 * dt;
    set_position(x, p[1] + lift * 388.0);
    let scale = 0.7 + 0.1 * get_health();
    set_scale(scale, scale);
}

fn on_trigger(other) {
    if get_state("finished") != 0.0 {
        return;
    }
    if other == "Laser A" || other == "Laser B" || other == "Laser C" {
        let hull = get_health();
        let effect = if hull < get_state("hull") { "damage" } else { "cooldown" };
        log_info(other + "; hull: " + to_string(to_int(hull)) + "; " + effect);
        set_state("hull", hull);
    } else if (other == "Star 1" || other == "Star 2" || other == "Star 3") && get_state(other) == 0.0 {
        set_state(other, 1.0);
        let cargo = get_state("cargo") + 1.0;
        set_state("cargo", cargo);
        log_info(other + " collected; cargo: " + to_string(to_int(cargo)) + "/3");
    } else if other == "Exit Beacon" && get_state("cargo") == 3.0 && get_health() > 0.0 {
        finish("won", 298.0);
    }
}

fn finish(result, bay_x) {
    set_state("finished", 1.0);
    set_scale(1.0, 1.0);
    set_position(bay_x, -198.0);
    log_info("mission " + result + "; cargo: " + to_string(to_int(get_state("cargo"))) +
        "/3; hull: " + to_string(to_int(get_health())));
}
