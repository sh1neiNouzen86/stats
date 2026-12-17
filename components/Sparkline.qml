import QtQuick
import qs.Commons
import qs.Commons as Commons

Item {
  id: root
  property var values: []
  property var secondaryValues: []
  property real maxValue: 100
  property bool autoScale: false
  property color strokeColor: Commons.Color.accent
  property color secondaryColor: Commons.Color.popups.text
  property color gridColor: Util.alpha(Commons.Color.popups.text, 0.12)
  property color backgroundColor: Util.alpha(Commons.Color.popups.text, 0.05)

  implicitHeight: Style.space(52)

  onValuesChanged: canvas.requestPaint()
  onSecondaryValuesChanged: canvas.requestPaint()
  onStrokeColorChanged: canvas.requestPaint()
  onWidthChanged: canvas.requestPaint()
  onHeightChanged: canvas.requestPaint()

  Rectangle {
    anchors.fill: parent
    radius: Math.min(4, Style.cornerRadius)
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

      // Subtle mid grid line
      ctx.strokeStyle = root.gridColor.toString()
      ctx.lineWidth = 1
      ctx.beginPath()
      ctx.moveTo(0, Math.round(h / 2) + 0.5)
      ctx.lineTo(w, Math.round(h / 2) + 0.5)
      ctx.stroke()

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

      function drawSeries(series, color, fillAlpha) {
        if (!series || series.length < 2) return
        var n = series.length
        var step = w / Math.max(1, n - 1)

        ctx.beginPath()
        for (var j = 0; j < n; j++) {
          var x = j * step
          var norm = Math.max(0, Math.min(1, series[j] / top))
          var y = h - norm * (h - 4) - 2
          if (j === 0) ctx.moveTo(x, y)
          else ctx.lineTo(x, y)
        }
        ctx.strokeStyle = color.toString()
        ctx.lineWidth = 1.6
        ctx.stroke()

        if (fillAlpha > 0) {
          ctx.lineTo(w, h)
          ctx.lineTo(0, h)
          ctx.closePath()
          ctx.fillStyle = Qt.rgba(color.r, color.g, color.b, fillAlpha)
          ctx.fill()
        }
      }

      drawSeries(root.secondaryValues, root.secondaryColor, 0.08)
      drawSeries(root.values, root.strokeColor, 0.22)
    }
  }
}
