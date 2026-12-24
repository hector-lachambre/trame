// Shows the drawing, and lets the reader move and zoom.
(() => {
  const MARGIN = 16;
  const LIMITS = [0.05, 8];
  // A word that is being typed is a mistake for a moment, which is not worth a message.
  const PATIENCE = 1000;
  const vscode = acquireVsCodeApi();
  const element = (id) => document.getElementById(id);
  const [view, drawing, state, level] = ["view", "drawing", "state", "level"].map(element);

  // `fits` follows the size of the panel, until the reader chooses a zoom.
  let camera = vscode.getState()?.camera ?? { x: 0, y: 0, zoom: 1, fits: true };

  let mistake;

  const place = () => {
    drawing.style.transform = `translate(${camera.x}px, ${camera.y}px) scale(${camera.zoom})`;
    level.textContent = `${Math.round(camera.zoom * 100)}%`;
    vscode.setState({ uri: document.body.dataset.uri, camera });
  };

  const fit = () => {
    const { naturalWidth: width, naturalHeight: height } = drawing;
    if (!width) return;
    const room = Math.min((view.clientWidth - 2 * MARGIN) / width, (view.clientHeight - 2 * MARGIN) / height);
    const zoom = Math.max(LIMITS[0], Math.min(room, 1));
    camera = {
      x: (view.clientWidth - width * zoom) / 2,
      y: (view.clientHeight - height * zoom) / 2,
      zoom,
      fits: true,
    };
    place();
  };

  /** Zooms around a point of the panel, its centre by default. */
  const zoomTo = (wanted, x = view.clientWidth / 2, y = view.clientHeight / 2) => {
    const zoom = Math.max(LIMITS[0], Math.min(wanted, LIMITS[1]));
    const ratio = zoom / camera.zoom;
    camera = { x: x - (x - camera.x) * ratio, y: y - (y - camera.y) * ratio, zoom, fits: false };
    place();
  };

  const move = (x, y) => {
    camera = { ...camera, x: camera.x + x, y: camera.y + y, fits: false };
    place();
  };

  window.addEventListener("message", async ({ data: { svg } }) => {
    clearTimeout(mistake);
    if (!svg) {
      mistake = setTimeout(() => {
        document.body.classList.add("is-stale");
        state.textContent = "The source has a mistake: see the Problems panel";
      }, PATIENCE);
      return;
    }
    document.body.classList.remove("is-stale");
    state.textContent = "";
    const address = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml" }));
    const next = new Image();
    next.src = address;
    // Decoded first, so that nothing flickers.
    await next.decode();
    const last = drawing.src;
    drawing.src = address;
    await drawing.decode();
    if (last) URL.revokeObjectURL(last);
    drawing.hidden = false;
    if (camera.fits) fit();
    else place();
  });

  view.addEventListener(
    "wheel",
    (event) => {
      event.preventDefault();
      // A pinch on a touchpad is a wheel with the control key.
      if (event.ctrlKey || event.metaKey) {
        zoomTo(camera.zoom * Math.exp(-event.deltaY / 200), event.clientX, event.clientY);
      } else {
        move(-event.deltaX, -event.deltaY);
      }
    },
    { passive: false },
  );

  view.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    view.setPointerCapture(event.pointerId);
    view.classList.add("is-dragged");
  });
  view.addEventListener("pointermove", (event) => {
    if (view.hasPointerCapture(event.pointerId)) move(event.movementX, event.movementY);
  });
  view.addEventListener("lostpointercapture", () => view.classList.remove("is-dragged"));
  view.addEventListener("dblclick", fit);

  const actions = {
    "+": () => zoomTo(camera.zoom * 1.25),
    "=": () => zoomTo(camera.zoom * 1.25),
    "-": () => zoomTo(camera.zoom / 1.25),
    0: fit,
    1: () => zoomTo(1),
    ArrowLeft: () => move(40, 0),
    ArrowRight: () => move(-40, 0),
    ArrowUp: () => move(0, 40),
    ArrowDown: () => move(0, -40),
  };
  view.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || !actions[event.key]) return;
    event.preventDefault();
    actions[event.key]();
  });
  element("in").addEventListener("click", actions["+"]);
  element("out").addEventListener("click", actions["-"]);
  element("fit").addEventListener("click", fit);
  level.addEventListener("click", actions[1]);

  new ResizeObserver(() => camera.fits && fit()).observe(view);
  vscode.postMessage("ready");
})();
