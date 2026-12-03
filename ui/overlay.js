const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const N = 24;
const levels = new Array(N).fill(0);
for (let i = 0; i < N; i++) $("bars").append(document.createElement("i"));

function draw() {
  const bars = $("bars").children;
  for (let i = 0; i < N; i++) bars[i].style.height = `${3 + Math.min(17, levels[i] * 120)}px`;
}

function setStatus(status, message) {
  const pill = $("pill");
  pill.classList.toggle("error", status === "error");
  const recording = status === "recording";
  $("bars").classList.toggle("hidden", !recording);
  $("time").classList.toggle("hidden", !recording);
  $("msg").classList.toggle("hidden", recording);
  $("icon").className = recording ? "dot" : status === "transcribing" ? "spin" : "";
  $("icon").classList.toggle("hidden", !(recording || status === "transcribing"));
  if (recording) { levels.fill(0); draw(); $("time").textContent = "0:00"; }
  $("msg").textContent =
    status === "transcribing" ? "Transcribing..." :
    status === "done" ? `✓ ${message}` :
    message || "";
  $("msg").title = message || "";
}

listen("status", (e) => setStatus(e.payload.status, e.payload.message));
listen("level", (e) => {
  levels.shift();
  levels.push(e.payload.level);
  draw();
  const s = Math.floor(e.payload.elapsed);
  $("time").textContent = `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
});
