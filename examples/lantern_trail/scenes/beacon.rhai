fn on_trigger(other) {
    if other != "Player" || get_switch("beacon_lit") {
        return;
    }
    if !get_switch("amber_spark") || !get_switch("mint_spark") {
        show_dialogue("Faro apagado", "Recoge una chispa en cada orilla. [E]");
        log_info("Beacon requires both sparks");
        return;
    }
    set_switch("beacon_lit", true);
    set_scale(1.35, 1.35);
    show_dialogue("Faro encendido | Victoria", "Las ruinas vuelven a brillar. [E]");
    log_info("Lantern Trail complete");
}
