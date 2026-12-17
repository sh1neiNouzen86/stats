.pragma library

function formatBytes(bytes) {
  var v = Number(bytes) || 0
  if (v <= 0) return "0 B"
  if (v >= 1099511627776) return (v / 1099511627776).toFixed(2) + " TB"
  if (v >= 1073741824) return (v / 1073741824).toFixed(1) + " GB"
  if (v >= 1048576) return (v / 1048576).toFixed(0) + " MB"
  if (v >= 1024) return (v / 1024).toFixed(0) + " KB"
  return Math.round(v) + " B"
}

function formatSpeed(bps) {
  var v = Number(bps) || 0
  if (v <= 0) return "0 B/s"
  if (v >= 1073741824) return (v / 1073741824).toFixed(1) + " GB/s"
  if (v >= 1048576) return (v / 1048576).toFixed(1) + " MB/s"
  if (v >= 1024) return (v / 1024).toFixed(0) + " KB/s"
  return Math.round(v) + " B/s"
}

function formatCompactSpeed(bps) {
  var v = Number(bps) || 0
  if (v >= 1048576) return (v / 1048576).toFixed(1) + "M"
  if (v >= 1024) return Math.round(v / 1024) + "K"
  return Math.round(v) + "B"
}

function formatFreq(mhz) {
  var v = Number(mhz) || 0
  if (v >= 1000) return (v / 1000).toFixed(2) + " GHz"
  if (v > 0) return Math.round(v) + " MHz"
  return "—"
}

function formatUptime(secs) {
  var s = Math.max(0, Math.floor(Number(secs) || 0))
  var d = Math.floor(s / 86400)
  var h = Math.floor((s % 86400) / 3600)
  var m = Math.floor((s % 3600) / 60)
  if (d > 0) return d + "d " + h + "h " + m + "m"
  if (h > 0) return h + "h " + m + "m"
  return m + "m"
}

function formatMinutes(mins) {
  if (mins === null || mins === undefined || mins <= 0) return "—"
  var h = Math.floor(mins / 60)
  var m = mins % 60
  if (h > 0) return h + "h " + m + "m"
  return m + "m"
}

function pushHistory(arr, value, maxLen) {
  var next = arr ? arr.slice() : []
  next.push(Number(value) || 0)
  while (next.length > maxLen) next.shift()
  return next
}
