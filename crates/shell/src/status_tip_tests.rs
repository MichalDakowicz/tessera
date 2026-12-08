use super::*;

fn tip(item: StatusItem, s: &Status) -> String {
    let mut out = vec![];
    write(&mut out, item, s);
    String::from_utf16(&out).unwrap()
}

fn vol(volume: Volume) -> String {
    tip(StatusItem::Volume, &Status { volume, ..Status::default() })
}

fn net(network: Network, name: &str) -> String {
    tip(StatusItem::Network, &Status { network, net_name: name.into(), ..Status::default() })
}

fn bat(percent: Option<u8>, power: Power, secs_left: Option<u32>) -> String {
    tip(StatusItem::Battery, &Status { battery: Battery { percent, power, secs_left }, ..Status::default() })
}

fn up(transport: Transport, internet: bool) -> Network {
    Network::Connected { transport, internet, bars: None }
}

#[test]
fn volume_text() {
    assert_eq!(vol(Volume::Live { percent: 45, muted: false }), "Volume 45%");
    assert_eq!(vol(Volume::Live { percent: 45, muted: true }), "Volume muted (45%)");
    assert_eq!(vol(Volume::Live { percent: 0, muted: false }), "Volume 0%");
    assert_eq!(vol(Volume::Unavailable), "No audio output device is installed");
}

#[test]
fn network_text() {
    assert_eq!(net(up(Transport::Wifi, true), "Home"), "Home (Internet access)");
    assert_eq!(net(up(Transport::Wifi, false), " Cafe "), "Cafe (No Internet)");
    assert_eq!(net(up(Transport::Ethernet, true), ""), "Ethernet (Internet access)");
    assert_eq!(net(up(Transport::Wifi, true), "  "), "Wi-Fi (Internet access)");
    assert_eq!(net(up(Transport::Other, false), ""), "Network (No Internet)");
    assert_eq!(net(Network::Disconnected, "Home"), "Not connected");
    assert_eq!(net(Network::Unknown, "Home"), "Network status unavailable");
}

#[test]
fn long_and_odd_names_are_bounded() {
    let long = "x".repeat(60);
    let t = net(up(Transport::Wifi, true), &long);
    assert_eq!(t, format!("{}… (Internet access)", "x".repeat(39)));
    // Exactly the limit is kept whole.
    let edge = "y".repeat(40);
    assert_eq!(net(up(Transport::Wifi, true), &edge), format!("{edge} (Internet access)"));
    assert_eq!(net(up(Transport::Wifi, true), "a\tb\nc"), "a b c (Internet access)");
}

#[test]
fn battery_text() {
    let on = Power::OnBattery;
    assert_eq!(bat(Some(64), on, Some(2 * 3600 + 15 * 60)), "Battery 64% (2 h 15 min remaining)");
    assert_eq!(bat(Some(64), on, Some(45 * 60 + 59)), "Battery 64% (45 min remaining)");
    assert_eq!(bat(Some(64), on, Some(3 * 3600)), "Battery 64% (3 h remaining)");
    assert_eq!(bat(Some(64), on, None), "Battery 64%");
    assert_eq!(bat(Some(64), Power::Charging, None), "Battery 64% (charging)");
    assert_eq!(bat(Some(100), Power::PluggedIn, None), "Battery 100% (plugged in)");
    // An estimate is only shown on battery; Windows gives no time to full.
    assert_eq!(bat(Some(64), Power::Charging, Some(600)), "Battery 64% (charging)");
    assert_eq!(bat(Some(64), Power::Unknown, Some(600)), "Battery 64%");
}

#[test]
fn battery_unknowns() {
    assert_eq!(bat(None, Power::Unknown, None), "Battery status unavailable");
    assert_eq!(bat(None, Power::OnBattery, Some(60)), "Battery status unavailable");
    assert_eq!(bat(None, Power::Charging, None), "Battery (charging)");
    assert_eq!(bat(None, Power::PluggedIn, None), "Battery (plugged in)");
}

#[test]
fn notification_text() {
    assert_eq!(tip(StatusItem::Notifications, &Status::default()), "Notification Center");
}

#[test]
fn appends_to_the_reused_buffer() {
    let mut out = Vec::with_capacity(64);
    write(&mut out, StatusItem::Notifications, &Status::default());
    let cap = out.capacity();
    out.clear();
    write(
        &mut out,
        StatusItem::Volume,
        &Status { volume: Volume::Live { percent: 7, muted: false }, ..Status::default() },
    );
    assert_eq!(String::from_utf16(&out).unwrap(), "Volume 7%");
    assert_eq!(out.capacity(), cap);
}
