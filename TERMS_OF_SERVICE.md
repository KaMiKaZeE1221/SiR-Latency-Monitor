# SiR Latency Monitor Terms of Service

**Effective date:** 17 December 2026  
**Last updated:** 17 December 2026

These Terms of Service ("Terms") cover the official SiR Latency Monitor desktop application, its read-only web dashboard, its logging and export features, and its built-in updater (together, the "Application"). SiR Latency Monitor is maintained by **SiR_KaMiKaZeE** ("we", "us", or "the maintainer"). SiR Latency Monitor was previously called NetPulse; these Terms also cover NetPulse releases.

## 1. Open-source licence

SiR Latency Monitor is free and open-source software distributed under the [GNU General Public License version 3](./LICENSE.txt) ("GPLv3"). Your rights to receive, run, study, modify, and redistribute GPL-covered code are governed by GPLv3. You do not need to accept these Terms merely to receive or run a GPL-covered copy, and these Terms do not reduce or replace rights granted by GPLv3.

These Terms describe the official Application, its documentation, its update channel and its support resources. Third-party components remain subject to their own licences, listed in [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md).

## 2. What the Application does

The Application measures network latency, jitter and packet loss on a Windows computer. Depending on the features you enable, it may:

- send ICMP echo requests (through the Windows ICMP API, or `ping.exe` if that is unavailable) or TCP connection attempts to the targets you configure;
- read the Windows routing table and network adapters to detect your gateway and local addresses;
- show alerts as Windows notifications;
- write probe results to CSV or JSONL log files and export session history to a file you choose;
- serve a read-only web dashboard to browsers on your network;
- register itself to start when you sign in to Windows; and
- check GitHub for new releases and download and run an update at your request.

Readings depend on your network, the targets you choose, Windows, firewalls, routers and other software, and may not match other tools.

## 3. Probing targets

You choose which hosts the Application probes. You are responsible for:

- probing only hosts and networks you are allowed to test;
- choosing intervals and targets that do not burden or disrupt other people's systems or networks; and
- complying with the acceptable-use rules of your network, internet provider and any service you probe.

The default targets are your detected gateway, your own computer (loopback) and public DNS resolvers (Cloudflare `1.1.1.1`, Google `8.8.8.8` and Quad9 `9.9.9.9`), which are probed at the interval you set. You can remove or disable any target.

## 4. Web dashboard and network access

The web dashboard is turned off by default and, when turned on, accepts connections from local network (LAN) addresses only by default. If you choose **Any network** or forward its port, you are responsible for:

- using it only on networks and devices you trust;
- protecting the access link and its access key, and creating a new key if a link is shared by mistake;
- configuring firewalls and routers safely; and
- making sure the people who can open the dashboard are allowed to see your targets and readings.

The dashboard uses unencrypted HTTP. Do not expose it directly to the public internet. The maintainer does not host, relay or control your dashboard traffic.

## 5. Your responsibilities

You are responsible for:

- having permission to run network monitoring on the computer and networks you use the Application with;
- protecting log files, exports and access links, which can reveal the addresses you monitor; and
- independently verifying readings before relying on them for commercial, contractual, safety-critical or other consequential decisions, including disputes with an internet provider.

You must not use the Application or its support resources unlawfully, to scan or attack systems without permission, to interfere with third-party services, or to misrepresent an affiliation with the maintainer.

## 6. Third-party services

Network features interact with services the maintainer does not operate, including GitHub (update checks and downloads), the hosts you configure as targets, and the network providers in between. Those services may change, fail, restrict access or process request data under their own terms and privacy policies. We are not responsible for third-party services.

## 7. Updates, changes and availability

We may add, change or remove features. We may publish security, compatibility or maintenance updates, but do not promise a particular update schedule or perpetual availability. Update checks can be turned off, and an update is only downloaded and installed when you choose to.

## 8. No warranty

To the fullest extent permitted by law, the Application and related resources are provided **"as is" and "as available"**, without warranties of any kind. Readings may be delayed, incomplete or incorrect. The Application is a general-purpose monitoring tool and is not designed as a safety system, emergency system or certified network-measurement instrument.

The warranty disclaimer in GPLv3 also applies to GPL-covered software. Nothing in these Terms excludes warranties, guarantees or remedies that cannot lawfully be excluded, including applicable rights under the Australian Consumer Law.

## 9. Limitation of liability

To the fullest extent permitted by law, the maintainer and contributors are not liable for indirect, incidental, special, consequential or punitive loss arising from the Application, including loss caused by inaccurate readings, network traffic generated by probes, dashboard exposure, data loss, downtime or third-party services.

Where liability cannot lawfully be excluded, it is limited only to the extent permitted by applicable law. Nothing in this section limits a non-excludable statutory right or remedy.

## 10. Ending use

You can stop using the Application at any time by quitting it, turning off launch at sign-in, or uninstalling it. Uninstalling keeps your settings in `%APPDATA%\SiR Latency Monitor` and any log files or exports you saved; delete them yourself if you no longer want them.

## 11. Changes to these Terms

We may update these Terms when the Application or legal requirements change. The date at the top identifies the current version. Material changes will be published in this repository.

## 12. Governing law

These Terms are governed by the laws of South Australia, Australia, subject to any mandatory laws and consumer protections that apply where you live.

## 13. Contact

For questions about these Terms, open an issue in the [SiR Latency Monitor GitHub repository](https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor/issues). Do not post private or sensitive information in a public issue.
