fn on_start() {
    log_info("starting health: " + to_string(get_health()) + " / " + to_string(get_max_health()));
}

fn on_trigger(other_name) {
    log_info("trigger: " + other_name + "; health: " + to_string(get_health()));
}

fn on_collision(other_name) {
    log_info("collision: " + other_name + "; health: " + to_string(get_health()));
    if !apply_damage(1) {
        log_info("additional damage blocked by invulnerability");
    }
}
