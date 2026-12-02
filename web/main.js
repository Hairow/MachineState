import init, { Engine } from './pkg/machine_state.js';

const SAMPLE_RATE = 60; // DeviceMotion 约 60Hz
let engine = null;
let running = false;
let wakeLock = null;
let timer = null;
let accBuf = [];          // 仅用于画频谱的原始缓存
const MAX_DRAW = 256;

const $ = (id) => document.getElementById(id);

function setState(text, cls) {
  const el = $('state');
  el.textContent = text;
  el.className = cls;
}

function log(msg) {
  $('log').textContent = (new Date().toLocaleTimeString() + ' ' + msg + '\n') +
                         $('log').textContent;
}

function onMotion(e) {
  if (!running || !engine) return;
  const a = e.accelerationIncludingGravity;
  const r = e.rotationRate;
  if (!a) return;
  const ax = a.x || 0, ay = a.y || 0, az = a.z || 0;
  const gx = (r && r.alpha) || 0, gy = (r && r.beta) || 0, gz = (r && r.gamma) || 0;

  engine.push(ax, ay, az, gx, gy, gz);

  // 画频谱用的原始缓存（去重力模长近似：直接存模长）
  const mag = Math.sqrt(ax*ax + ay*ay + az*az) - 9.8;
  accBuf.push(Math.abs(mag));
  if (accBuf.length > MAX_DRAW) accBuf.shift();
}

function drawSpectrum() {
  const cv = $('spec');
  const ctx = cv.getContext('2d');
  const W = cv.width, H = cv.height;
  ctx.clearRect(0, 0, W, H);
  ctx.strokeStyle = '#4fc3f7';
  ctx.beginPath();
  const n = accBuf.length;
  for (let i = 0; i < n; i++) {
    const x = (i / MAX_DRAW) * W;
    const y = H - Math.min(accBuf[i] * 20, H);
    i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y);
  }
  ctx.stroke();
}

function tick() {
  if (!running || !engine) return;
  const res = engine.analyze(); // [state, conf, vib, action, gvar]
  const [state, conf, vib, action, gvar] = res;
  const names = ['关停', '怠速', '作业'];
  const classes = ['off', 'idle', 'run'];
  setState(names[state] || '未知', classes[state] || 'off');
  $('conf').textContent = `置信度: ${(conf * 100).toFixed(0)}%`;
  $('feat').textContent =
    `振动: ${vib.toFixed(2)} | 动作: ${action.toFixed(2)} | 角速度: ${gvar.toFixed(2)}`;
  drawSpectrum();
}

async function start() {
  // iOS 必须用户手势内申请
  if (typeof DeviceMotionEvent !== 'undefined' &&
      typeof DeviceMotionEvent.requestPermission === 'function') {
    const r = await DeviceMotionEvent.requestPermission();
    if (r !== 'granted') { log('陀螺仪/加速度权限被拒'); return; }
  }
  // 屏幕常亮
  try {
    if ('wakeLock' in navigator) {
      wakeLock = await navigator.wakeLock.request('screen');
      log('屏幕常亮已开启');
    }
  } catch (e) { log('WakeLock 失败: ' + e.message); }

  engine = new Engine(SAMPLE_RATE);
  running = true;
  accBuf = [];
  window.addEventListener('devicemotion', onMotion);
  timer = setInterval(tick, 300);

  $('btnStart').disabled = true;
  $('btnStop').disabled = false;
  $('calOff').disabled = false;
  $('calIdle').disabled = false;
  $('calRun').disabled = false;
  log('开始采集');
}

function stop() {
  running = false;
  window.removeEventListener('devicemotion', onMotion);
  if (timer) { clearInterval(timer); timer = null; }
  if (wakeLock) { wakeLock.release(); wakeLock = null; }
  $('btnStart').disabled = false;
  $('btnStop').disabled = true;
  $('calOff').disabled = true;
  $('calIdle').disabled = true;
  $('calRun').disabled = true;
  setState('已停止', 'off');
  log('已停止');
}

function calibrate(state) {
  if (!engine) return;
  engine.calibrate(state);
  log(`已标定: ${['关停','怠速','作业'][state]}`);
}

window.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden' && running) {
    log('页面进入后台，采集可能暂停');
  }
});

$('btnStart').addEventListener('click', start);
$('btnStop').addEventListener('click', stop);
$('calOff').addEventListener('click', () => calibrate(0));
$('calIdle').addEventListener('click', () => calibrate(1));
$('calRun').addEventListener('click', () => calibrate(2));

init().then(() => log('WASM 已加载'));