# Deployment

A typical setup: Shairport Sync on the AirPlay receiver, and Mosquitto, nginx, Homebridge and this service on an always-on machine. The examples use `receiver` and `hub.example.com` as placeholder names, and the default topics `shairport` and `shairport-sync-mqtt-client`.

## Shairport Sync

It must publish the topics in [MQTT-RECEIVER.md](MQTT-RECEIVER.md) (`status`, `instance`, `stats`, ...). Upstream releases don't yet; they come from [this pull request](https://github.com/hgonzale/shairport-sync/pull/1). In `/etc/shairport-sync.conf`:

```
metadata =
{
	enabled = "yes";
	include_cover_art = "yes";   // only for publish_cover
};

mqtt =
{
	enabled = "yes";
	hostname = "hub.example.com";
//	username = "receiver";      // only with Mosquitto accounts
//	password = "...";
	topic = "shairport";         // = player.topic here
	publish_parsed = "yes";      // title, artist, album, volume, playing
	publish_retain = "yes";      // required
	publish_cover = "yes";       // optional: cover art on the page
	enable_remote = "yes";       // transport controls
	stats_interval = 2.0;        // optional; this service reads it from `instance`
};
```

## Mosquitto

The receiver reaches the broker over the network, so Mosquitto needs a network listener. Since Mosquitto 2.0, a network listener refuses clients without an account unless you allow anonymous access. Retained state must survive a broker restart: Debian's `/etc/mosquitto/mosquitto.conf` already sets `persistence true`; keep it.

The minimal setup is for a LAN where you trust every device. In `/etc/mosquitto/conf.d/local.conf`:

```
listener 1883
allow_anonymous true
```

### Optional: accounts and ACL

Each layer covers something different:

- **Accounts** (`password_file`) keep out clients without a password.
- **The ACL** (`acl_file`) limits what each logged-in client can do. Without it, any client, for example a buggy Homebridge plugin or one whose password leaked, can publish a fake retained `shairport/status`, overwrite this service's state, or send remote commands.
- **Neither encrypts traffic.** Anyone who can sniff the LAN sees messages and passwords; that would need TLS, which this service doesn't support.

Replace `allow_anonymous true` with:

```
password_file /etc/mosquitto/passwd
acl_file /etc/mosquitto/acl
```

`/etc/mosquitto/acl`, one user per client:

```
user receiver
topic readwrite shairport/#

user shairport-sync-mqtt-client
topic read shairport/#
topic write shairport/remote
topic readwrite shairport-sync-mqtt-client/#

user homebridge
topic read shairport-sync-mqtt-client/#
topic write shairport/remote
```

Create each account with `sudo mosquitto_passwd /etc/mosquitto/passwd <user>` (add `-c` the first time to create the file), then restart Mosquitto. Set the matching `username`/`password` in Shairport Sync and Homebridge, and give this service its password as in [install.md](install.md#4-broker-account).

## nginx

Proxy the page from an existing TLS server block. The SSE stream must not be buffered:

```nginx
location /airplay/ {
    proxy_pass http://127.0.0.1:8497;
}

location = /airplay/sse {
    proxy_pass http://127.0.0.1:8497;
    proxy_http_version 1.1;
    proxy_set_header Connection "";
    proxy_buffering off;
    proxy_cache off;
    proxy_read_timeout 1h;
}
```

The app has no authentication. Restrict access in nginx (`allow`/`deny` for your LAN, or `auth_basic`).

## Homebridge

With [homebridge-easy-mqtt](https://github.com/mpatfield/homebridge-easy-mqtt), a sensor that trips when the player is down or stalled, and a play/pause switch. Easy MQTT is a platform plugin: add these to the `accessories` list of its `HomebridgeEasyMQTT` platform entry, or enter the same fields in its settings page. The text after `|` in a topic is a [value transformer](https://github.com/mpatfield/homebridge-easy-mqtt/wiki/Advanced-Topic-Notation#value-transformer). These haven't been run against Homebridge; check both accessories after adding them.

```json
{
    "info": { "name": "AirPlay problem", "type": "OccupancySensor" },
    "mqtt": { "broker": "mqtt://localhost", "username": "homebridge", "password": "..." },
    "topicGetOccupancyDetected": "shairport-sync-mqtt-client/state|value === 'down' || value === 'stalled'",
    "valueOccupancyDetected": "true"
},
{
    "info": { "name": "AirPlay", "type": "Switch" },
    "mqtt": { "broker": "mqtt://localhost", "username": "homebridge", "password": "..." },
    "topicGetOn": "shairport-sync-mqtt-client/playing",
    "topicSetOn": "shairport/remote|value === 1 ? 'play' : 'pause'",
    "valueOn": "1",
    "valueOff": "0"
}
```

Leave out `username` and `password` without Mosquitto accounts.
