# SiR Latency Monitor Privacy Policy

**Effective date:** 17 December 2026  
**Last updated:** 17 December 2026

This Privacy Policy explains how the official SiR Latency Monitor desktop application, its read-only web dashboard, its logging and export features, and its built-in updater (together, the "Application") handle information. SiR Latency Monitor is maintained by **SiR_KaMiKaZeE** ("we", "us", or "the maintainer"). SiR Latency Monitor was previously called NetPulse; this Policy also covers NetPulse releases.

## Privacy at a glance

- The Application has no user accounts, advertising, analytics or maintainer-operated telemetry service.
- Targets, readings, history, settings and logs are processed and stored on your computer.
- The maintainer does not receive your targets, readings, IP addresses, network details or usage history.
- Specific features make the network requests described below.
- Log files and session exports are created locally and leave your computer only if you choose to share them.

Because the Application does not report launches to the maintainer, the maintainer cannot identify or count its users.

## 1. Information processed locally

The Application may process the following on your computer:

- the targets you configure (names, addresses, probe type, port, colour) and whether each is enabled;
- probe results: latency, success or failure, error messages, jitter, packet loss and timestamps;
- your computer's name, local IP addresses, network adapter names and default gateway, used for gateway detection and the web dashboard links;
- appearance, window, alert, logging, update and web dashboard preferences, including the dashboard's port, scope and access key; and
- window size and position.

Settings are stored in `%APPDATA%\SiR Latency Monitor\settings.json` and the window position in the same folder. Probe history is kept in memory only and is cleared when you quit or reset the session. If you turn on logging, probe results are written to CSV or JSONL files in `%APPDATA%\SiR Latency Monitor\logs` or a folder you choose. None of this is uploaded to the maintainer.

The app was called NetPulse before version 1.4.0. On the first launch after the rename (or when installing over NetPulse), the contents of `%APPDATA%\NetPulse` are copied into `%APPDATA%\SiR Latency Monitor` on your computer so your settings carry over. The old folder is left in place; you can delete it once you have checked the new version.

## 2. Network-connected features and third parties

| Feature | When it is used | Information sent or exposed | Recipient |
|---|---|---|---|
| **Latency probes** | While monitoring is running and a target is enabled | ICMP echo requests or TCP connection attempts from your IP address | The hosts you configure (by default your gateway, your own computer, Cloudflare `1.1.1.1`, Google `8.8.8.8` and Quad9 `9.9.9.9`) and the networks in between |
| **Name resolution** | When a target is a host name rather than an IP address | A DNS query for that name | Your configured DNS resolver |
| **Update checks and downloads** | On startup when **Check for updates on startup** is on (the default), when you click **Check for updates**, and when you download an update | Ordinary request data such as your IP address, the time and a user agent containing the SiR Latency Monitor version | GitHub |
| **Web dashboard** | Only while you have it turned on | Your target names, addresses, readings, summary statistics, theme and colours | Browsers that open the dashboard link; LAN addresses only unless you choose **Any network** |
| **Notifications** | When alerts are on and a target crosses an alert threshold | The alert text | Windows' notification system on your computer |
| **External links** | Only when you open the release page or a link | Ordinary browser request data | The destination website |

These services control the information they receive under their own policies, including the [GitHub General Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

The Application does not sell personal information and does not use it for advertising.

## 3. Web dashboard

The web dashboard is turned off by default. When on, it serves a read-only page over unencrypted HTTP on the port you choose. In LAN mode SiR Latency Monitor rejects requests from public addresses. Access requires a private key that is part of the link; the key is stored in your settings file, may appear in browser history on devices that open the link, and can be replaced at any time with **New access key**. The dashboard cannot change settings, targets or logs.

## 4. Logs and exports

Log files and session exports contain the addresses you monitor, timestamps and results. Review them before sharing. Once you send a file to another person or service, that recipient's privacy practices apply.

## 5. Retention and deletion

Settings remain until you change them or delete `%APPDATA%\SiR Latency Monitor`. Log files and exports remain wherever they were saved until you delete them. Uninstalling the Application keeps settings, logs and exports. Probe history in memory is cleared when the Application quits.

The maintainer has no server-side record about you to delete, because the Application does not upload one. Third parties such as GitHub and the hosts you probe may keep request data under their own policies.

## 6. Security

The Application processes data locally and keeps network features off or LAN-only by default. No software is completely secure. Take care when exposing the web dashboard and when sharing logs or access links.

If you find a security or privacy issue, contact the maintainer through the repository without posting sensitive details publicly.

## 7. Children's privacy

The Application is not directed to children and does not knowingly collect children's personal information.

## 8. Your choices

You can:

- add, disable or remove any target, including the defaults;
- turn off automatic update checks in Settings › About › Updates;
- keep the web dashboard off, or limit it to your local network, and replace its access key;
- turn logging off or change where logs are written; and
- delete settings, logs and exports at any time.

## 9. Changes to this Policy

We may update this Policy when the Application or legal requirements change. The date at the top identifies the current version. Material changes will be published in this repository.

## 10. Contact

For privacy questions, open an issue in the [SiR Latency Monitor GitHub repository](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor/issues). Do not post private or sensitive information in a public issue.
