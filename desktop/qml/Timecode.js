.pragma library

// Même numérotation que gm_core::Timecode. Les coordonnées de montage
// restent des indices entiers, y compris au saut de minute.
function supportsDropFrame(fps) {
    return fps[1] > 0 && (fps[0] * 1001 === fps[1] * 30000
                        || fps[0] * 1001 === fps[1] * 60000)
}

function format(frame, fps, dropFrame) {
    const nominal = Math.round(fps[0] / fps[1])
    const step = dropFrame && supportsDropFrame(fps) ? nominal / 15 : 0
    let count = Math.max(0, Math.round(frame))
    let seconds = 0
    if (step) {
        const minute = nominal * 60 - step
        const block = 10 * minute + step
        // Ne pas dépasser la précision entière de Qt même lorsque la
        // séquence approche de 2^53 images. Compter par blocs de dix minutes.
        seconds = Math.floor(count / block) * 600
        count %= block
        count += step * Math.floor(Math.max(0, count - step) / minute)
    }
    seconds += Math.floor(count / nominal)
    const two = n => String(n).padStart(2, "0")
    return two(Math.floor(seconds / 3600)) + ":" + two(Math.floor(seconds / 60) % 60)
         + ":" + two(seconds % 60) + (step ? ";" : ":")
         + String(count % nominal).padStart(nominal > 100 ? 3 : 2, "0")
}

function parse(text, fps, dropFrame) {
    if (text.length < 11 || text.length > 30) return -1
    const fields = text.split(/[:;]/)
    if (fields.length !== 4) return -1
    const nominal = Math.round(fps[0] / fps[1])
    const step = dropFrame && supportsDropFrame(fps) ? nominal / 15 : 0
    const minutes = Number(fields[0]) * 60 + Number(fields[1])
    const blocks = Math.floor(minutes / 10)
    const label = (minutes % 10 * 60 + Number(fields[2])) * nominal + Number(fields[3])
    const frame = blocks * (600 * nominal - 9 * step) + (label - step * (minutes % 10))
    return Number.isSafeInteger(frame) && frame >= 0
        && format(frame, fps, dropFrame) === text ? frame : -1
}
