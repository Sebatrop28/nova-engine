fn on_trigger(other) {
    if other != "Player" {
        return;
    }
    if !get_switch("has_lantern") {
        show_dialogue("Puerta de las ruinas", "Busca a Alba en el centro de la aldea. [E]");
        log_info("Gate requires the lantern");
        return;
    }
    set_switch("in_ruins", true);
    transfer_map("ruins.ron", 72, -168);
}
