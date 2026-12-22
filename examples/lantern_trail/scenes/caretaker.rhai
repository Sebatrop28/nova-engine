fn on_trigger(other) {
    if other != "Player" || get_switch("has_lantern") {
        return;
    }
    set_switch("has_lantern", true);
    show_dialogue("Alba | Guardiana del valle", "Toma el farol y cruza la puerta al este. [E]");
    log_info("Lantern received from Alba");
}
