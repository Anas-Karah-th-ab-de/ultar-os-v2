# Dienste und ihre Rechte

Erzeugt von `tools/doku-generieren.py` aus `rootfs/etc/ultar/services/` · Für: Entwickler, Sicherheitsprüfer

**Nicht von Hand ändern.** Quelle ändern und das Werkzeug neu laufen lassen.

71 Dienstdateien. „Kennung“ ist die Benutzernummer. Bedeutung der Rechte: [technik/kern.md](../technik/kern.md).

| Dienst | Kennung | Kernrechte | Netz | Ausgabe | Startet |
|---|---|---|---|---|---|
| `accountd` | 818 | `file_admin` | an | alle | beim Start |
| `agentd` | 834 | – | aus | alle | beim Start |
| `anzeigetreiber` | 870 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `apptestd` | 880 | – | an | phone, desktop | bei Bedarf |
| `audiod` | 823 | `sound` | aus | phone, desktop | beim Start |
| `authd` | 813 | – | aus | phone, desktop | beim Start |
| `btd` | 827 | `net_admin`, `bluetooth`, `input_inject` | aus | phone, desktop | bei Bedarf |
| `bus` | 801 | – | aus | alle | beim Start |
| `calendard` | 822 | – | aus | phone, desktop | bei Bedarf |
| `call` | 829 | – | an | phone, desktop | beim Start |
| `camerad` | 846 | `camera` | aus | phone, desktop | bei Bedarf |
| `captured` | 825 | `file_admin` | aus | phone, desktop | bei Bedarf |
| `compositor` | 811 | `raw_device` | aus | phone, desktop | beim Start |
| `contactsd` | 847 | – | aus | phone, desktop | bei Bedarf |
| `desktop` | 816 | – | aus | desktop | durch das System |
| `devd` | 804 | `device_consent` | aus | alle | beim Start |
| `displayd` | 817 | – | aus | phone, desktop | beim Start |
| `docsignd` | 853 | – | aus | phone, desktop | bei Bedarf |
| `eapd` | 877 | – | aus | phone, desktop | bei Bedarf |
| `firstboot` | root | `raw_device`, `file_admin` | aus | alle | beim Start |
| `folderwatch` | 864 | – | aus | phone, desktop | beim Start |
| `foreign` | 844 | `mount`, `set_id`, `cell_chown`, `late_files` | an | phone, desktop | beim Start |
| `heartbeat` | 65534 | – | aus | alle | durch das System |
| `ident` | root | – | aus | alle | beim Start |
| `installer` | 840 | `raw_device` | aus | desktop, phone, server | beim Start |
| `launcher` | 805 | `mount`, `set_id`, `file_admin`, `manage_groups`, `kill_any` | an | phone, desktop | beim Start |
| `llm` | 810 | `compute` | an | alle | durch das System |
| `llmbus` | 835 | – | aus | alle | beim Start |
| `llmcloud` | 837 | – | an | alle | bei Bedarf |
| `lock` | 814 | – | aus | desktop | durch das System |
| `logd` | 802 | – | aus | alle | beim Start |
| `mediad` | 824 | – | aus | phone, desktop | bei Bedarf |
| `mesh` | 833 | – | an | phone, desktop, server | bei Bedarf |
| `mobile-dialog` | 815 | – | aus | phone | bei Bedarf |
| `mobile-lock` | 814 | – | aus | phone | durch das System |
| `mobile` | 816 | – | aus | phone | durch das System |
| `modeld` | 859 | – | aus | alle | beim Start |
| `netd` | 826 | `net_admin`, `set_time` | an | phone, desktop | beim Start |
| `netztreiber-e1000` | 861 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-e610-b` | 858 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-e610` | 857 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-igb` | 869 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-ixgbe` | 872 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-rtl8139` | 867 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-rtl8168` | 871 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber-vmxnet3` | 868 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `netztreiber` | 856 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `notifyd` | 821 | – | aus | phone, desktop | beim Start |
| `npu-treiber` | 876 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `ocrd` | 845 | `compute` | aus | phone, desktop | bei Bedarf |
| `osk` | 839 | – | aus | phone, desktop | beim Start |
| `powerd` | 819 | – | aus | phone, desktop | beim Start |
| `printd` | 854 | – | an | phone, desktop | bei Bedarf |
| `reader` | 878 | – | aus | phone, desktop | beim Start |
| `screend` | 843 | – | aus | phone, desktop | bei Bedarf |
| `seat` | 848 | `device_nodes` | aus | phone, desktop | beim Start |
| `sessiond` | 820 | – | aus | phone, desktop | beim Start |
| `settingsd` | 803 | – | aus | alle | beim Start |
| `sshd` | 850 | – | an | phone, desktop | beim Start |
| `stampd` | 879 | – | an | phone, desktop | bei Bedarf |
| `sysdialog` | 815 | – | aus | desktop | bei Bedarf |
| `taskd` | 860 | – | aus | phone, desktop | bei Bedarf |
| `tontreiber` | 863 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `updated` | 841 | `raw_device` | an | desktop, phone, server | bei Bedarf |
| `usb4treiber` | 873 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `usbtreiber-b` | 875 | `device_handle`, `input_inject` | aus | alle | nur mit freigegebenem Gerät |
| `usbtreiber` | 862 | `device_handle`, `input_inject` | aus | alle | nur mit freigegebenem Gerät |
| `voiced` | 842 | `compute` | an | alle | beim Start |
| `volumed` | 828 | `mount` | aus | phone, desktop | bei Bedarf |
| `wlantreiber` | 874 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
| `zufallsquelle` | 855 | `device_handle` | aus | alle | nur mit freigegebenem Gerät |
