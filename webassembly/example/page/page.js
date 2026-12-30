const [source, run, stop, progress, output] = ["source", "run", "stop", "progress", "output"].map(
  (name) => document.getElementById(name),
);
let worker;

function setRunning(running) {
  run.disabled = running;
  stop.disabled = !running;
}

function startWorker() {
  worker = new Worker("worker.js");
  worker.onmessage = ({ data }) => {
    if (data.output) output.append(data.output);
    if (data.progress) progress.value = data.progress;
    if (data.error) {
      output.append(data.error);
      replaceWorker();
    }
    if (data.finished) setRunning(false);
  };
  worker.onerror = () => {
    output.append("The worker stopped with an error.\n");
    setRunning(false);
  };
  setRunning(false);
}

// This stops a script at any place, also in a long operation in C.
function replaceWorker() {
  worker.terminate();
  startWorker();
}

run.onclick = () => {
  output.textContent = "";
  progress.value = 0;
  setRunning(true);
  worker.postMessage(source.value);
};
stop.onclick = replaceWorker;
startWorker();
