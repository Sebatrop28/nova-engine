const status = document.querySelector("#nova-status");

try {
    const { default: init, start_game } = await import("./pkg/nova_runtime.js");
    await init();
    start_game();
    status.hidden = true;
} catch (error) {
    status.textContent = "Could not start NOVA. Run build.sh, then serve this bundle over HTTP.";
    console.error(error);
}
