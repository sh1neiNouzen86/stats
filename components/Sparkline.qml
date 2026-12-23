import QtQuick
import qs.Commons
import qs.Commons as Commons

Item {
  id: root
  property var values: []
  property var secondaryValues: []
  property real maxValue: 100
  property bool autoScale: false
  property string peakLabel: ""
  property color strokeColor: Commons.Color.accent
  property color secondaryColor: Util.alpha(Commons.Color.popups.text, 0.72)
  property color gridColor: Util.alpha(Commons.Color.popups.text, 0.11)
  property color backgroundColor: Util.alpha(Commons.Color.popups.text, 0.04)

  implicitHeight: Style.space(50)

  onValuesChanged: canvas.requestPaint()
  onSecondaryValuesChanged: canvas.requestPaint()
  onStrokeColorChanged: canvas.requestPaint()
  onWidthChanged: canvas.requestPaint()
  onHeightChanged: canvas.requestPaint()

  Rectangle {
    anchors.fill: parent
    radius: Math.min(6, Style.cornerRadius)
    color: root.backgroundColor
    border.width: 1
    border.color: root.gridColor
  }

  Canvas {
    id: canvas
    anchors.fill: parent
    anchors.margins: 2

    onPaint: {
      var ctx = getContext("2d")
      var w = width
      var h = height
      ctx.clearRect(0, 0, w, h)
      if (w <= 2 || h <= 2) return

      // Subtle hairline quarter & mid grid guides
      ctx.strokeStyle = root.gridColor.toString()
      ctx.lineWidth = 1
      var fracs = [0.25, 0.5, 0.75]
      for (var f = 0; f < fracs.length; f++) {
        var gy = Math.round(h * fracs[f]) + 0.5
        ctx.beginPath()
        ctx.moveTo(0, gy)
        ctx.lineTo(w, gy)
        ctx.stroke()
      }

      var top = root.maxValue > 0 ? root.maxValue : 1
      if (root.autoScale) {
        var peak = 1
        var i
        for (i = 0; i < root.values.length; i++) {
          if (root.values[i] > peak) peak = root.values[i]
        }
        for (i = 0; i < root.secondaryValues.length; i++) {
          if (root.secondaryValues[i] > peak) peak = root.secondaryValues[i]
        }
        top = peak * 1.15
      }

      function drawSmoothSeries(series, color, fillAlpha, lineW) {
        if (!series || series.length < 2) return
        var n = series.length
        var step = w / Math.max(1, n - 1)
        var pts = []
        for (var j = 0; j < n; j++) {
          var x = j * step
          var norm = Math.max(0, Math.min(1, series[j] / top))
          var y = h - norm * (h - 6) - 3
          pts.push({ x: x, y: y })
        }

        ctx.beginPath()
        ctx.moveTo(pts[0].x, pts[0].y)
        for (var k = 1; k < pts.length; k++) {
          var prev = pts[k - 1]
          var curr = pts[k]
          var mx = (prev.x + curr.x) * 0.5
          var my = (prev.y + curr.y) * 0.5
          ctx.quadraticCurveTo(prev.x, prev.y, mx, my)
        }
        var last = pts[pts.length - 1]
        ctx.lineTo(last.x, last.y)

        ctx.strokeStyle = color.toString()
        ctx.lineWidth = lineW
        ctx.stroke()

        if (fillAlpha > 0) {
          ctx.lineTo(w, h)
          ctx.lineTo(0, h)
          ctx.closePath()
          ctx.fillStyle = Qt.rgba(color.r, color.g, color.b, fillAlpha)
          ctx.fill()
        }
      }

      drawSmoothSeries(root.secondaryValues, root.secondaryColor, 0.07, 1.3)
      drawSmoothSeries(root.values, root.strokeColor, 0.20, 1.8)
    }
  }

  PlainText {
    visible: root.peakLabel.length > 0
    anchors.top: parent.top
    anchors.right: parent.right
    anchors.topMargin: Style.space(3)
    anchors.rightMargin: Style.space(5)
    text: root.peakLabel
    color: Util.alpha(Commons.Color.popups.text, 0.55)
    font.pixelSize: Style.font.caption
  }
}
