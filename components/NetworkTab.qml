import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var network: ({})
  property var rxHistory: []
  property var txHistory: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.network.interface
            ? (String(root.network.interface) + (root.network.wifi_ssid ? (" · " + String(root.network.wifi_ssid)) : ""))
            : (root.strings ? root.strings.t("net.offline") : "Offline")
      font.bold: true
      font.pixelSize: Style.font.subtitle
      Layout.fillWidth: true
    }
    PlainText {
      visible: !!root.network.up
      text: String(root.network.ipv4 || "")
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
  }

  Sparkline {
    Layout.fillWidth: true
    values: root.rxHistory
    secondaryValues: root.txHistory
    autoScale: true
  }

  RowLayout {
    Layout.fillWidth: true
    spacing: Style.space(8)

    Rectangle {
      Layout.fillWidth: true
      implicitHeight: dlCol.implicitHeight + Style.space(10)
      radius: Math.min(6, Style.cornerRadius)
      color: root.panelBg
      ColumnLayout {
        id: dlCol
        anchors.fill: parent
        anchors.margins: Style.space(5)
        spacing: 2
        PlainText {
          text: "↓ " + (root.strings ? root.strings.t("net.download") : "Download")
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: Fmt.formatSpeed(root.network.rx_bytes_per_sec)
          color: Commons.Color.accent
          font.bold: true
        }
        PlainText {
          text: Fmt.formatBytes(root.network.rx_total_bytes)
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
      }
    }

    Rectangle {
      Layout.fillWidth: true
      implicitHeight: ulCol.implicitHeight + Style.space(10)
      radius: Math.min(6, Style.cornerRadius)
      color: root.panelBg
      ColumnLayout {
        id: ulCol
        anchors.fill: parent
        anchors.margins: Style.space(5)
        spacing: 2
        PlainText {
          text: "↑ " + (root.strings ? root.strings.t("net.upload") : "Upload")
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: Fmt.formatSpeed(root.network.tx_bytes_per_sec)
          font.bold: true
        }
        PlainText {
          text: Fmt.formatBytes(root.network.tx_total_bytes)
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }

  // Connectivity status (HTTP default per upstream #3791)
  Rectangle {
    visible: !!(root.network.connectivity && root.network.connectivity.enabled)
    Layout.fillWidth: true
    implicitHeight: connRow.implicitHeight + Style.space(10)
    radius: Math.min(6, Style.cornerRadius)
    color: root.panelBg

    RowLayout {
      id: connRow
      anchors.fill: parent
      anchors.margins: Style.space(5)
      spacing: Style.space(6)

      PlainText {
        text: (root.strings ? root.strings.t("net.connectivity") : "Connectivity")
              + " (" + String((root.network.connectivity && root.network.connectivity.mode) || "http").toUpperCase() + ")"
        color: root.muted
        font.pixelSize: Style.font.bodySmall
        Layout.fillWidth: true
      }

      PlainText {
        readonly property var conn: root.network.connectivity || ({})
        text: conn.online === true
              ? ("Online" + (conn.latency_ms !== null && conn.latency_ms !== undefined ? (" · " + Math.round(Number(conn.latency_ms)) + " ms") : ""))
              : conn.online === false ? "Offline" : "Checking…"
        color: conn.online === true ? Commons.Color.accent
             : conn.online === false ? Commons.Color.urgent
             : root.muted
        font.bold: true
        font.pixelSize: Style.font.bodySmall
      }
    }
  }

  // Wi-Fi link details
  Rectangle {
    visible: root.network.kind === "wifi" && !!root.network.up
    Layout.fillWidth: true
    implicitHeight: wifiCol.implicitHeight + Style.space(10)
    radius: Math.min(6, Style.cornerRadius)
    color: root.panelBg

    ColumnLayout {
      id: wifiCol
      anchors.fill: parent
      anchors.margins: Style.space(5)
      spacing: Style.space(3)

      RowLayout {
        Layout.fillWidth: true
        PlainText {
          text: root.strings ? root.strings.t("net.wifi") : "Wi-Fi Link"
          color: root.muted
          font.bold: true
          font.pixelSize: Style.font.bodySmall
        }
        Item { Layout.fillWidth: true }
        PlainText {
          text: (root.network.wifi_signal_dbm !== null && root.network.wifi_signal_dbm !== undefined ? (root.network.wifi_signal_dbm + " dBm") : "")
                + (root.network.wifi_freq_mhz ? (" · " + Math.round(root.network.wifi_freq_mhz) + " MHz") : "")
          font.pixelSize: Style.font.bodySmall
        }
      }

      RowLayout {
        Layout.fillWidth: true
        visible: !!root.network.wifi_rx_mbps || !!root.network.wifi_tx_mbps
        PlainText {
          text: "Link PHY"
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        Item { Layout.fillWidth: true }
        PlainText {
          text: "RX " + Number(root.network.wifi_rx_mbps || 0).toFixed(0) + " Mbps · TX " + Number(root.network.wifi_tx_mbps || 0).toFixed(0) + " Mbps"
          font.pixelSize: Style.font.bodySmall
        }
      }

      RowLayout {
        Layout.fillWidth: true
        PlainText {
          text: root.network.gateway ? ("GW " + String(root.network.gateway)) : "Sockets"
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        Item { Layout.fillWidth: true }
        PlainText {
          text: "TCP " + Number(root.network.tcp_connections || 0) + " · UDP " + Number(root.network.udp_sockets || 0)
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
