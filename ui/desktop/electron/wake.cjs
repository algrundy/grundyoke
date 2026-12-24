// Wake-on-LAN for remote mode (decision 0025, slice 2).
//
// The runtime host may be suspended by its idle policy while this window is
// open. When a request cannot reach the server and the host does not answer
// on SSH, the main process broadcasts magic packets, waits for the host, and
// lets the caller retry. The launcher (run-smackstation.py) supplies the host
// and MACs and restores the SSH tunnel once the host is back. Without that
// configuration the desktop never sends a packet.

const dgram = require('node:dgram');
const net = require('node:net');

const MAC = /^[0-9A-Fa-f]{2}(:[0-9A-Fa-f]{2}){5}$/;
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

/** Wake settings from `{ host, macs }` text (configFromEnvironment), or null when unset. */
function wakeConfig({ host: hostText = '', macs: macsText = '' } = {}) {
  const host = hostText.trim();
  const macs = macsText.split(',').map((mac) => mac.trim()).filter(Boolean);
  if (!host && macs.length === 0) return null;
  const octets = IPV4.exec(host);
  if (!octets || octets.slice(1).some((part) => Number(part) > 255)) {
    throw new Error('GRUNDYOKE_DESKTOP_WAKE_HOST must be an IPv4 address');
  }
  if (macs.length === 0 || !macs.every((mac) => MAC.test(mac))) {
    throw new Error('GRUNDYOKE_DESKTOP_WAKE_MACS must list MAC addresses separated by commas');
  }
  return { host, macs };
}

/** A magic packet: six 0xFF bytes, then the MAC sixteen times. */
function magicPacket(mac) {
  const address = Buffer.from(mac.replace(/:/g, ''), 'hex');
  return Buffer.concat([Buffer.alloc(6, 0xff), ...Array(16).fill(address)]);
}

/** Broadcasts a packet per MAC to the limited and /24 broadcast addresses and the host. */
function sendMagicPackets({ host, macs }) {
  const targets = ['255.255.255.255', host.replace(/\.\d+$/, '.255'), host];
  return new Promise((resolve) => {
    const socket = dgram.createSocket('udp4');
    socket.on('error', () => { socket.close(); resolve(); });
    socket.bind(() => {
      socket.setBroadcast(true);
      const sends = [];
      for (const mac of macs) {
        const packet = magicPacket(mac);
        for (const target of targets) {
          sends.push(new Promise((done) => socket.send(packet, 9, target, () => done())));
        }
      }
      Promise.all(sends).then(() => { socket.close(); resolve(); });
    });
  });
}

/** Whether the host accepts a TCP connection on its SSH port. */
function hostReachable(host, port = 22, timeoutMs = 2000) {
  return new Promise((resolve) => {
    const socket = net.connect({ host, port });
    const finish = (answer) => { socket.destroy(); resolve(answer); };
    socket.setTimeout(timeoutMs, () => finish(false));
    socket.once('connect', () => finish(true));
    socket.once('error', () => finish(false));
  });
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

class Waker {
  /**
   * @param config From wakeConfig.
   * @param deps Test seams: send, reachable, sleep, now.
   */
  constructor(config, deps = {}) {
    this.config = config;
    this.send = deps.send || sendMagicPackets;
    this.reachable = deps.reachable || ((host) => hostReachable(host));
    this.sleep = deps.sleep || sleep;
    this.now = deps.now || Date.now;
    this.pending = null;
  }

  /** Whether the host is not answering, so a failed request may mean it is asleep. */
  async asleep() {
    return !(await this.reachable(this.config.host));
  }

  /** Wakes the host and resolves when SSH answers. Concurrent callers share one wake. */
  wake(timeoutMs = 90000) {
    if (!this.pending) {
      this.pending = this.run(timeoutMs).finally(() => { this.pending = null; });
    }
    return this.pending;
  }

  async run(timeoutMs) {
    const deadline = this.now() + timeoutMs;
    let resend = 0;
    while (this.now() < deadline) {
      if (this.now() >= resend) {
        await this.send(this.config);
        resend = this.now() + 10000;
      }
      if (await this.reachable(this.config.host)) return;
      await this.sleep(1000);
    }
    throw new Error(`Smackstation did not wake within ${Math.round(timeoutMs / 1000)} s`);
  }
}

module.exports = { Waker, wakeConfig, magicPacket, sendMagicPackets, hostReachable };
