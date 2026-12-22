fn on_trigger(other) {
    if other == "Player" && !get_switch("mint_spark") {
        set_switch("mint_spark", true);
        set_scale(0.25, 0.25);
        show_dialogue("Chispa verde", "El farol recoge la chispa del este. [E]");
        log_info("Mint spark collected");
    }
}
