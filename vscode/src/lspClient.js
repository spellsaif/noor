'use strict';

const { spawn } = require('child_process');
const { EventEmitter } = require('events');

/**
 * Zero-dependency JSON-RPC 2.0 over stdio client for `noor lsp`.
 * Implements byte-accurate Content-Length framing per LSP 3.17.
 */
class LspClient extends EventEmitter {
  /**
   * @param {object} options
   * @param {string} options.command Path to `noor` executable.
   * @param {string[]} [options.args] Arguments (default: ['lsp']).
   * @param {string} [options.cwd] Working directory for the server process.
   * @param {(line: string) => void} [options.onLog] Diagnostic/stderr logger.
   * @param {boolean} [options.trace] When true, logs outgoing/incoming JSON-RPC payloads.
   */
  constructor(options) {
    super();
    this.command = options.command || 'noor';
    this.args = options.args || ['lsp'];
    this.cwd = options.cwd || undefined;
    this.onLog = typeof options.onLog === 'function' ? options.onLog : () => {};
    this.trace = Boolean(options.trace);

    this.proc = null;
    this.nextId = 1;
    /** @type {Map<number, { resolve: Function, reject: Function, timer: NodeJS.Timeout }>} */
    this.pending = new Map();
    /** @type {Map<string, Set<(params: any) => void>>} */
    this.notificationHandlers = new Map();
    this.recvBuffer = Buffer.alloc(0);
    this.initialized = false;
    this.capabilities = {};
    this.stopping = false;
  }

  /**
   * Subscribe to a server-to-client LSP notification (e.g. `textDocument/publishDiagnostics`).
   * @param {string} method
   * @param {(params: any) => void} handler
   * @returns {() => void} Unsubscribe callback.
   */
  onNotification(method, handler) {
    if (!this.notificationHandlers.has(method)) {
      this.notificationHandlers.set(method, new Set());
    }
    this.notificationHandlers.get(method).add(handler);
    return () => {
      const set = this.notificationHandlers.get(method);
      if (set) set.delete(handler);
    };
  }

  /**
   * Spawn the `noor lsp` process and perform the `initialize` / `initialized` handshake.
   * @param {object} [initParams]
   * @returns {Promise<any>} The `initialize` result payload.
   */
  async start(initParams = {}) {
    if (this.proc) {
      throw new Error('LspClient is already running');
    }
    this.stopping = false;
    this.recvBuffer = Buffer.alloc(0);

    this.onLog(`[noor-lsp] starting: ${this.command} ${this.args.join(' ')}`);
    const proc = spawn(this.command, this.args, {
      cwd: this.cwd,
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.proc = proc;

    const spawnError = new Promise((_, reject) => {
      proc.once('error', (err) => {
        this.onLog(`[noor-lsp] spawn error: ${err.message}`);
        reject(err);
      });
    });

    proc.stdout.on('data', (chunk) => this._onStdoutData(chunk));
    proc.stderr.on('data', (chunk) => {
      const text = chunk.toString('utf8').trimEnd();
      if (text) this.onLog(`[noor-lsp stderr] ${text}`);
    });
    proc.on('exit', (code, signal) => {
      this.onLog(`[noor-lsp] exited (code=${code}, signal=${signal})`);
      this._rejectAllPending(new Error(`noor lsp exited (code=${code}, signal=${signal})`));
      this.proc = null;
      this.initialized = false;
      this.emit('exit', { code, signal, expected: this.stopping });
    });

    const params = {
      processId: process.pid,
      clientInfo: { name: 'noor-vscode', version: '0.2.0' },
      rootUri: initParams.rootUri ?? null,
      capabilities: {
        textDocument: {
          synchronization: { didSave: true },
          hover: { contentFormat: ['markdown', 'plaintext'] },
          completion: { completionItem: { snippetSupport: false } },
          signatureHelp: {
            signatureInformation: {
              parameterInformation: { labelOffsetSupport: false },
            },
          },
          definition: {},
          references: {},
          rename: {},
          documentSymbol: {},
          formatting: {},
          publishDiagnostics: {},
        },
      },
      ...initParams,
    };

    const result = await Promise.race([
      this.sendRequest('initialize', params, 10000),
      spawnError,
    ]);

    this.capabilities = (result && result.capabilities) || {};
    this.initialized = true;
    this.sendNotification('initialized', {});
    return result;
  }

  /**
   * Gracefully shut down the language server (`shutdown` + `exit`).
   */
  async stop() {
    if (!this.proc) return;
    this.stopping = true;
    const proc = this.proc;
    try {
      await this.sendRequest('shutdown', null, 2000);
      this.sendNotification('exit', null);
    } catch {
      // Ignore shutdown errors when already exiting.
    }
    await new Promise((resolve) => {
      if (!this.proc) {
        resolve();
        return;
      }
      const timer = setTimeout(() => {
        try {
          proc.kill();
        } catch {
          // Process already dead.
        }
        resolve();
      }, 1000);
      proc.once('exit', () => {
        clearTimeout(timer);
        resolve();
      });
    });
    this.proc = null;
    this.initialized = false;
  }

  /**
   * Send a JSON-RPC request and await its response.
   * @param {string} method
   * @param {any} params
   * @param {number} [timeoutMs=5000]
   * @returns {Promise<any>}
   */
  sendRequest(method, params, timeoutMs = 5000) {
    if (!this.proc || !this.proc.stdin.writable) {
      return Promise.reject(new Error('noor lsp is not running'));
    }
    const id = this.nextId++;
    const payload = { jsonrpc: '2.0', id, method, params };
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`LSP request '${method}' timed out after ${timeoutMs}ms`));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        this._writeMessage(payload);
      } catch (err) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(err);
      }
    });
  }

  /**
   * Send a JSON-RPC notification (no response expected).
   * @param {string} method
   * @param {any} params
   */
  sendNotification(method, params) {
    if (!this.proc || !this.proc.stdin.writable) return;
    this._writeMessage({ jsonrpc: '2.0', method, params });
  }

  _writeMessage(obj) {
    const body = JSON.stringify(obj);
    const bodyBuf = Buffer.from(body, 'utf8');
    const header = `Content-Length: ${bodyBuf.length}\r\n\r\n`;
    if (this.trace) {
      this.onLog(`[trace ->] ${body}`);
    }
    this.proc.stdin.write(header, 'ascii');
    this.proc.stdin.write(bodyBuf);
  }

  _onStdoutData(chunk) {
    this.recvBuffer = Buffer.concat([this.recvBuffer, chunk]);
    while (true) {
      const headerEnd = this.recvBuffer.indexOf('\r\n\r\n');
      if (headerEnd === -1) break;
      const headerText = this.recvBuffer.slice(0, headerEnd).toString('ascii');
      const match = /Content-Length:\s*(\d+)/i.exec(headerText);
      if (!match) {
        // Malformed header; drop up to delimiter to resynchronize.
        this.recvBuffer = this.recvBuffer.slice(headerEnd + 4);
        continue;
      }
      const contentLength = parseInt(match[1], 10);
      const totalLength = headerEnd + 4 + contentLength;
      if (this.recvBuffer.length < totalLength) break;

      const bodyText = this.recvBuffer.slice(headerEnd + 4, totalLength).toString('utf8');
      this.recvBuffer = this.recvBuffer.slice(totalLength);

      if (this.trace) {
        this.onLog(`[trace <-] ${bodyText}`);
      }

      let msg;
      try {
        msg = JSON.parse(bodyText);
      } catch (err) {
        this.onLog(`[noor-lsp] failed to parse JSON: ${err.message}`);
        continue;
      }
      this._handleMessage(msg);
    }
  }

  _handleMessage(msg) {
    if (msg && Object.prototype.hasOwnProperty.call(msg, 'id') && !msg.method) {
      const entry = this.pending.get(msg.id);
      if (entry) {
        clearTimeout(entry.timer);
        this.pending.delete(msg.id);
        if (msg.error) {
          const err = new Error(msg.error.message || 'LSP error');
          err.code = msg.error.code;
          entry.reject(err);
        } else {
          entry.resolve(msg.result);
        }
      }
      return;
    }

    if (msg && typeof msg.method === 'string') {
      const handlers = this.notificationHandlers.get(msg.method);
      if (handlers) {
        for (const fn of handlers) {
          try {
            fn(msg.params);
          } catch (err) {
            this.onLog(`[noor-lsp] notification handler error for ${msg.method}: ${err.message}`);
          }
        }
      }
    }
  }

  _rejectAllPending(err) {
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(err);
    }
    this.pending.clear();
  }
}

module.exports = { LspClient };
