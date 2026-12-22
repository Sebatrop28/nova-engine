fn on_trigger(other) {
    if other == "Player" && !get_switch("amber_spark") {
        set_switch("amber_spark", true);
        set_scale(0.25, 0.25);
        show_dialogue("Chispa ambar", "El farol recoge la chispa del oeste. [E]");
        log_info("Amber spark collected");
    }
}
