'use strict'

const { EventEmitter } = require('node:events')
const native = require('./index.js')

const DEFAULT_REOPEN_DELAY_MS = 500
const IO_ERR_TAG = '\x01'

function decodeError(err) {
  if (err == null || typeof err.message !== 'string' || !err.message.startsWith(IO_ERR_TAG)) return err
  const [, kind, errno, ...rest] = err.message.split(IO_ERR_TAG)
  const message = rest.join(IO_ERR_TAG)
  if (typeof err.stack === 'string') err.stack = err.stack.replace(err.message, message)
  err.message = message
  err.kind = kind
  if (errno) err.errno = Number(errno)
  return err
}

function rethrow(err) {
  throw decodeError(err)
}

function openNative(path, baudRate, options) {
  try {
    return native.open(path, baudRate, options)
  } catch (err) {
    rethrow(err)
  }
}

function closedError() {
  return Object.assign(new Error('port closed'), { code: 'Closing' })
}

function isPortClosed(err) {
  return err != null && (err.code === 'Closing' || err.message === 'port closed')
}

function isNonIoError(err) {
  return err instanceof TypeError || (err != null && err.code === 'InvalidArg')
}

class SerialPort extends EventEmitter {
  #port
  #path
  #baudRate
  #nativeOptions
  #autoReopen
  #reopenDelayMs
  #userClosed = false
  #closePromise = null
  #reopenLoop = null
  #cancelDelay = null
  #dataRunning = false

  constructor(port, config) {
    super()
    this.#port = port
    this.#path = config.path
    this.#baudRate = config.baudRate
    this.#nativeOptions = config.nativeOptions
    this.#autoReopen = config.autoReopen
    this.#reopenDelayMs = config.reopenDelayMs
  }

  on(event, listener) {
    super.on(event, listener)
    if (event === 'data') this.#syncDataLoop()
    return this
  }

  addListener(event, listener) {
    return this.on(event, listener)
  }

  prependListener(event, listener) {
    super.prependListener(event, listener)
    if (event === 'data') this.#syncDataLoop()
    return this
  }

  removeListener(event, listener) {
    super.removeListener(event, listener)
    if (event === 'data') this.#syncDataLoop()
    return this
  }

  off(event, listener) {
    return this.removeListener(event, listener)
  }

  removeAllListeners(event) {
    if (arguments.length === 0) {
      super.removeAllListeners()
      this.#syncDataLoop()
    } else {
      super.removeAllListeners(event)
      if (event === 'data') this.#syncDataLoop()
    }
    return this
  }

  #syncDataLoop() {
    if (this.#userClosed || this.#reopenLoop) return
    const hasListeners = this.listenerCount('data') > 0
    if (hasListeners && !this.#dataRunning) {
      this.#startData()
    } else if (!hasListeners && this.#dataRunning) {
      this.#stopData()
    }
  }

  #startData() {
    const port = this.#port
    port.startData((err, data) => {
      if (port !== this.#port || this.#userClosed) return
      if (err) {
        this.#dataRunning = false
        void this.#onIoError(decodeError(err))
        return
      }
      this.emit('data', data)
    })
    this.#dataRunning = true
  }

  #stopData() {
    this.#dataRunning = false
    this.#port.stopData()
  }

  #sleep(ms) {
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.#cancelDelay = null
        resolve()
      }, ms)
      this.#cancelDelay = () => {
        clearTimeout(timer)
        this.#cancelDelay = null
        resolve()
      }
    })
  }

  #emitError(err, required) {
    if (required || this.listenerCount('error') > 0) {
      this.emit('error', err)
    }
  }

  #onIoError(err) {
    if (this.#userClosed || isPortClosed(err)) return Promise.resolve()
    if (this.#autoReopen) {
      if (this.#reopenLoop) return this.#reopenLoop
      this.#emitError(err, false)
      if (this.#userClosed) return Promise.resolve()
      this.emit('disconnect', err)
      if (this.#userClosed) return Promise.resolve()
      return this.#reopen()
    }
    const closing = this.close(0)
    this.#emitError(err, true)
    return closing
  }

  #reopen() {
    if (this.#userClosed || !this.#autoReopen) return Promise.resolve()
    if (this.#reopenLoop) return this.#reopenLoop

    const loop = (async () => {
      try {
        this.#stopData()
        await this.#port.close(0).catch(() => {})

        while (this.#autoReopen && !this.#userClosed) {
          this.emit('reconnecting')
          if (this.#userClosed) return
          await this.#sleep(this.#reopenDelayMs)
          if (this.#userClosed) return
          try {
            this.#port = openNative(this.#path, this.#baudRate, this.#nativeOptions)
            if (this.#reopenLoop === loop) this.#reopenLoop = null
            this.emit('reopen')
            this.#syncDataLoop()
            return
          } catch (err) {
            this.#emitError(err, false)
          }
        }
      } finally {
        if (this.#reopenLoop === loop) this.#reopenLoop = null
      }
    })()

    this.#reopenLoop = loop
    return loop
  }

  async #whenReady() {
    if (this.#reopenLoop) await this.#reopenLoop
    if (this.#userClosed) throw closedError()
  }

  async #withReopen(run, retry) {
    while (true) {
      await this.#whenReady()
      const port = this.#port
      try {
        return await run(port)
      } catch (caught) {
        const err = decodeError(caught)
        if (this.#userClosed || isNonIoError(err) || !this.#autoReopen) throw err
        if (isPortClosed(err)) {
          if (retry && (this.#reopenLoop || port !== this.#port)) continue
          throw err
        }
        const reopening = this.#onIoError(err)
        if (!retry) throw err
        await reopening
      }
    }
  }

  write(data) {
    return this.#withReopen((port) => port.write(data), false)
  }

  flush() {
    return this.#withReopen((port) => port.flush(), false)
  }

  setBaudRate(baudRate) {
    if (this.#userClosed) throw closedError()
    if (!this.#reopenLoop) {
      try {
        this.#port.setBaudRate(baudRate)
      } catch (err) {
        rethrow(err)
      }
    }
    this.#baudRate = baudRate
  }

  read(maxLen) {
    if (this.#userClosed) return Promise.reject(closedError())
    if (this.listenerCount('data') > 0) {
      return Promise.reject(Object.assign(new Error("port has 'data' listeners"), { code: 'InvalidArg' }))
    }
    return this.#withReopen((port) => {
      if (this.listenerCount('data') > 0) {
        return Promise.reject(Object.assign(new Error("port has 'data' listeners"), { code: 'InvalidArg' }))
      }
      return port.read(maxLen)
    }, true)
  }

  close(flushTimeoutMs) {
    this.#userClosed = true
    this.#cancelDelay?.()
    this.#closePromise ??= (async () => {
      if (this.#reopenLoop) {
        await this.#reopenLoop.catch(() => {})
      }
      this.#stopData()
      await this.#port.close(flushTimeoutMs).catch(rethrow)
      this.emit('close')
    })()
    return this.#closePromise
  }

  async *[Symbol.asyncIterator]() {
    while (!this.#userClosed) {
      try {
        yield await this.read()
      } catch (err) {
        if (this.#userClosed && isPortClosed(err)) return
        throw err
      }
    }
  }
}

function open(path, baudRate, options) {
  const {
    autoReopen = false,
    reopenDelayMs = DEFAULT_REOPEN_DELAY_MS,
    ...nativeOptions
  } = options ?? {}
  const parsedDelay = reopenDelayMs == null ? DEFAULT_REOPEN_DELAY_MS : Number(reopenDelayMs)
  const port = openNative(path, baudRate, nativeOptions)
  return new SerialPort(port, {
    path,
    baudRate,
    nativeOptions,
    autoReopen: Boolean(autoReopen),
    reopenDelayMs: Number.isFinite(parsedDelay) ? Math.max(0, parsedDelay) : DEFAULT_REOPEN_DELAY_MS,
  })
}

module.exports = { open, SerialPort }
