import QtQuick

Canvas {
    id: icon
    property string symbol
    property color ink: "#ecf2f8"
    implicitWidth: 18
    implicitHeight: implicitWidth
    antialiasing: true
    onSymbolChanged: requestPaint()
    onInkChanged: requestPaint()
    onPaint: {
        const c = getContext("2d")
        c.reset()
        c.scale(width / 24, height / 24)
        c.strokeStyle = ink
        c.fillStyle = ink
        c.lineWidth = 1.8
        c.lineCap = "round"
        c.lineJoin = "round"
        function path(p, fill = false) {
            c.beginPath()
            c.moveTo(p[0], p[1])
            for (let i=2; i<p.length; i+=2) c.lineTo(p[i], p[i+1])
            if (fill) { c.closePath(); c.fill() } else c.stroke()
        }
        function circle(x, y, r) {
            c.beginPath()
            c.arc(x, y, r, 0, Math.PI*2)
            c.stroke()
        }
        switch (symbol) {
        case "range":
            path([7,5,4,5,4,19,7,19])
            path([17,5,20,5,20,19,17,19])
            path([8,12,16,12])
            break
        case "spark":
            path([10,3,12.4,10,19,12,12.4,14.4,10,21,7.6,14.4,1,12,7.6,10,10,3])
            path([19,2,19,8])
            path([16,5,22,5])
            break
        case "eye":
        case "eyeOff":
            c.beginPath(); c.moveTo(2,12); c.bezierCurveTo(8,2,16,2,22,12)
            c.bezierCurveTo(16,22,8,22,2,12); c.stroke()
            circle(12,12,3)
            if (symbol === "eyeOff") path([3,3,21,21])
            break
        case "copy": c.strokeRect(8,8,13,13); path([5,16,3,16,3,3,16,3,16,5]); break
        case "minimize": path([4,13,20,13]); break
        case "maximize": c.strokeRect(4,4,16,16); break
        case "restore": c.strokeRect(4,8,12,12); path([8,8,8,4,20,4,20,16,16,16]); break
        case "workspace": c.strokeRect(2.5,4,19,16); path([3,14,21,14]); path([8,4,8,14]); break
        case "edit": c.strokeRect(2,5,12,5); c.strokeRect(10,14,12,5); path([17,5,22,5]); path([2,19,7,19]); break
        case "queue": path([3,6,9,10,3,14],true); path([13,7,21,7]); path([13,12,21,12]); path([3,18,21,18]); break
        case "menu": path([3,5,21,5]); path([3,12,21,12]); path([3,19,21,19]); break
        case "down": path([6,9,12,15,18,9]); break
        case "back": path([15,6,9,12,15,18]); break
        case "next": path([9,6,15,12,9,18]); break
        case "open":
            path([3,19,3,5,9,5,12,8,20,8,20,11])
            path([3,19,6,11,22,11,19,19,3,19])
            break
        case "save":
            path([3,3,16,3,21,8,21,21,3,21,3,3])
            path([8,3,8,9,15,9,15,3]); path([7,20,7,14,17,14,17,20]); break
        case "import":
        case "export":
            path([3,15,3,20,21,20,21,15])
            path([12,3,12,15])
            path(symbol === "export" ? [6,9,12,3,18,9] : [6,9,12,15,18,9])
            break
        case "play": path([6,3,21,12,6,21], true); break
        case "stop": c.fillRect(5,5,14,14); break
        case "pause": c.fillRect(5,5,5,14); c.fillRect(14,5,5,14); break
        case "previous":
        case "forward":
            if (symbol === "previous") { c.translate(24,0); c.scale(-1,1) }
            path([4,5,15,12,4,19], true); path([19,5,19,19]); break
        case "undo":
        case "redo":
            if (symbol === "redo") { c.translate(24,0); c.scale(-1,1) }
            path([9,4,3,10,9,16])
            c.beginPath(); c.moveTo(4,10); c.lineTo(13,10); c.quadraticCurveTo(21,10,21,19); c.stroke()
            break
        case "loop":
            path([4,11,4,6,20,6,17,3]); path([20,13,20,18,4,18,7,21]); break
        case "add": path([5,12,19,12]); path([12,5,12,19]); break
        case "minus": path([5,12,19,12]); break
        case "cut":
            circle(6,5.5,3); circle(6,18.5,3)
            path([8,8,21,20]); path([8,16,21,4]); break
        case "key": path([12,3,21,12,12,21,3,12,12,3]); break
        case "marked": path([12,2,22,12,12,22,2,12], true); break
        case "curve":
            c.beginPath(); c.moveTo(3,18); c.bezierCurveTo(14,18,10,6,21,6); c.stroke()
            c.fillRect(1,16,4,4); c.fillRect(19,4,4,4); break
        case "type": path([4,8,4,4,20,4,20,8]); path([12,4,12,20]); path([8,20,16,20]); break
        case "search": circle(10,10,6.5); path([15,15,21,21]); break
        case "close": path([5,5,19,19]); path([19,5,5,19]); break
        case "fit": path([3,9,3,4,8,4]); path([16,4,21,4,21,9]); path([3,15,3,20,8,20]); path([16,20,21,20,21,15]); break
        case "grid":
            c.strokeRect(2,5,20,14); c.lineWidth=1
            path([9,5,9,19]); path([15,5,15,19]); path([2,10,22,10]); path([2,14,22,14]); break
        case "lock":
        case "free":
            c.strokeRect(5,10,14,11)
            c.beginPath(); c.moveTo(8,10); c.lineTo(8,7); c.arc(12,7,4,Math.PI,2*Math.PI)
            if (symbol === "lock") c.lineTo(16,10)
            c.stroke(); path([12,14,12,17]); break
        case "magnet":
            c.beginPath(); c.moveTo(4,4); c.lineTo(4,13); c.arc(12,13,8,Math.PI,0,true)
            c.lineTo(20,4); c.lineTo(15,4); c.lineTo(15,13); c.arc(12,13,3,0,Math.PI)
            c.lineTo(9,4); c.closePath(); c.stroke(); path([4,8,9,8]); path([15,8,20,8]); break
        case "link":
            c.save(); c.translate(12,12); c.rotate(-Math.PI/4)
            c.beginPath(); c.moveTo(-2,-4); c.arc(-7,0,4,-Math.PI/2,Math.PI/2,true); c.lineTo(-2,4); c.stroke()
            c.beginPath(); c.moveTo(2,-4); c.arc(7,0,4,-Math.PI/2,Math.PI/2); c.lineTo(2,4); c.stroke()
            path([-5,0,5,0]); c.restore(); break
        case "bin": c.strokeRect(3,3,7,7); c.strokeRect(14,3,7,7); c.strokeRect(3,14,7,7); c.strokeRect(14,14,7,7); break
        case "video": c.strokeRect(3,4,18,16); path([10,8,16,12,10,16],true); break
        case "speaker": path([3,9,7,9,12,4,12,20,7,15,3,15,3,9])
            c.beginPath(); c.arc(11,12,6,-0.75,0.75); c.stroke()
            c.beginPath(); c.arc(11,12,10,-0.75,0.75); c.stroke(); break
        case "trash":
            path([3,6,21,6]); path([9,6,9,3,15,3,15,6]); path([6,6,7,21,17,21,18,6]); path([10,10,10,17]); path([14,10,14,17]); break
        case "tune":
            for (let i=0; i<3; ++i) {
                const x = [8,16,10][i], y = 5+i*7
                path([2,y,x-2.5,y]); path([x+2.5,y,22,y]); circle(x,y,2.4)
            }
            break
        case "cursor": path([5,3,20,13,13,14,10,21,5,3]); break
        case "check": path([4,12,10,18,21,6]); break
        case "alert": path([12,2,22,20,2,20,12,2]); path([12,9,12,13]); c.fillRect(11,16,2,2); break
        case "help":
            circle(12,12,9); c.beginPath(); c.moveTo(9,9); c.bezierCurveTo(10,4,18,8,14,11)
            c.lineTo(12,13); c.lineTo(12,14); c.stroke(); c.fillRect(11,16,2,2); break
        }
    }
}
