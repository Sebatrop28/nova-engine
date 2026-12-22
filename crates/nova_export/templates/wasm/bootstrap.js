const status = document.querySelector("#nova-status");

const canvas = document.querySelector("#nova-game[data-nova-display]");
if (canvas) {
    const { width, height } = canvas;
    const fitDisplay = () => {
        const scale = Math.min(1, window.innerWidth / width, window.innerHeight / height);
        canvas.style.setProperty("--nova-display-scale", scale);
    };
    window.addEventListener("resize", fitDisplay);
    fitDisplay();
}

function trackAudioContexts() {
    const contexts = new Set();
    const constructors = new Map();
    for (const name of ["AudioContext", "webkitAudioContext"]) {
        const AudioContext = window[name];
        if (typeof AudioContext !== "function") continue;
        if (!constructors.has(AudioContext)) {
            constructors.set(AudioContext, new Proxy(AudioContext, {
                construct(target, args, newTarget) {
                    const context = Reflect.construct(target, args, newTarget);
                    contexts.add(context);
                    return context;
                },
            }));
        }
        window[name] = constructors.get(AudioContext);
    }

    function resumeAudio() {
        for (const context of contexts) {
            if (context.state === "closed") {
                contexts.delete(context);
            } else if (context.state === "suspended") {
                context.resume().catch(error => console.warn("Could not resume NOVA audio.", error));
            }
        }
    }

    for (const event of ["pointerdown", "touchend", "click", "keydown"]) {
        window.addEventListener(event, resumeAudio, { capture: true });
    }
}

try {
    trackAudioContexts();
    const { default: init, start_game } = await import("./pkg/nova_runtime.js");
    await init();
    start_game();
    status.hidden = true;
} catch (error) {
    status.textContent = "Could not start NOVA. Run build.sh, then serve this bundle over HTTP.";
    console.error(error);
}
