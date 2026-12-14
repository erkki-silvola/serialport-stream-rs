// Async read/write loop, the Node.js counterpart of the `tokio_async_rw` Rust example.
// Usage: node examples/async_rw.mjs <path> <baud> [--reopen]
import { createRequire } from 'node:module'

const require = createRequire(import.meta.url)
const { open } = require('../wrapper.js')

const WRITE_PAYLOAD = Buffer.from([0x0a, 0xc0])

const args = process.argv.slice(2)
const reopen = args.includes('--reopen')
const [path, baud] = args.filter((a) => a !== '--reopen')
if (!path || !baud) {
  console.error('usage: node examples/async_rw.mjs <path> <baud> [--reopen]')
  process.exit(1)
}

console.log(`Opening ${path} @ ${baud} baud`)
const port = open(path, Number(baud), { dtrOnOpen: true, autoReopen: reopen, reopenDelayMs: 500 })
if (reopen) {
  port.on('error', (err) => console.error(`io error: ${err.message}`))
  port.on('disconnect', (err) => console.log(`disconnect: ${err.message}`))
  port.on('reconnecting', () => console.log('reconnecting…'))
  port.on('reopen', () => console.log('reopened'))
}

let stopping = false
process.on('SIGINT', () => {
  console.log('\nCtrl+C — exiting')
  stopping = true
  void port.close()
})

console.log('Read / write with Promise read() + write()')
console.log('-'.repeat(80))

const hex = (buf) => `[${[...buf].map((b) => b.toString(16).toUpperCase().padStart(2, '0')).join(', ')}]`

while (!stopping) {
  try {
    await port.write(WRITE_PAYLOAD)
    await port.flush()
    console.log(`payload ${hex(WRITE_PAYLOAD)} written and flushed`)
    const data = await port.read(256)
    console.log(`received ${data.length} bytes: ${hex(data)}`)
  } catch (e) {
    if (stopping || e.message === 'port closed') break
    console.error(`io error: ${e.message}`)
    break
  }
}
await port.close()
