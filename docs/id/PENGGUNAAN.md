# Panduan pengguna

[English](../USER_GUIDE.md) | [Dukungan platform](PLATFORM.md)

## Memulai

Pilih paket yang sesuai dengan arsitektur dan versi OS. Windows menyediakan installer per pengguna dan ZIP portabel. Di Ubuntu 24.04 x64 pasang `.deb` dengan `sudo apt install ./Browserin-linux-x64.deb`. Di Mac Apple Silicon buka `.dmg` dan salin aplikasi ke Applications. Cocokkan nilai SHA-256 dengan manifest di rilis sebelum membuka paket. [Paket rilis](https://github.com/insansimple/browserin/releases) | [Verifikasi dan rollback](RILIS.md)

Buat satu profil untuk tiap akun yang ingin dipakai bersamaan. Tab baru menggunakan profil yang dipilih. Buka tab Ephemeral untuk sesi sementara. Di Windows, tekan `Ctrl+Shift+T` untuk membuka kembali tab reguler, `Ctrl+Shift+A` untuk mencari tab, dan `Ctrl+L` untuk fokus ke kolom alamat. Aktifkan pemulihan sesi dari pengaturan jika ingin membuka kembali tab reguler setelah restart.

## Pengujian web

Di Windows, aktifkan Mode Developer untuk mengakses F12, Dual-View, Mobile Sim, dan Web Diagnostics. Dual-View menampilkan dua pane dengan profil yang sama. Mobile Sim membantu memeriksa viewport dan lokasi uji. Di Linux dan macOS, buka Konfigurasi Space melalui pustaka untuk memakai inspektor mesin, **Ukur Ulang**, dan dropdown **Lebar viewport**. Pilih lebar perangkat atau **Lebar jendela**, lalu tutup pustaka untuk melihat situs. Pilihan berlaku pada tab itu hingga ditutup. Lebar viewport menyesuaikan ruang jendela yang tersedia. [Matriks fitur](PLATFORM.md)

## Brankas sandi

Di build pengembangan Linux dan macOS, pilih tab reguler lalu buka brankas dari **Pengaturan dan pustaka**. Masukkan alamat origin HTTPS atau alamat pengembangan lokal, nama pengguna, dan kata sandi. **Isi Sandi** tersedia di situs dengan origin yang cocok. Kirim formulir login sendiri setelah bidang terisi. Tab Ephemeral tidak dapat mengakses sandi tersimpan.

macOS menggunakan Keychain. Ubuntu memerlukan `libsecret-tools` dan Secret Service seperti GNOME Keyring yang dapat diakses. Jika Browserin melaporkan penyimpanan aman atau kunci tidak tersedia, buka kunci penyimpanan OS lalu coba lagi. Cadangkan penyimpanan kredensial OS dan data Browserin sebelum memindahkannya ke akun atau perangkat lain.

## Filter konten

Di Windows, perisai situs menampilkan status pemblokiran. Pilih tingkat Agresif di pengaturan untuk memakai daftar pelacak pihak ketiga dan pengecualian kompatibilitas EasyPrivacy.

Pada prarilis rc.5 di Linux dan macOS, klik perisai di bilah alamat untuk melihat status dan membuka pengaturan. Pilih **Kecualikan Situs** jika filter mengganggu halaman. Pengecualian berlaku pada domain dan subdomainnya. Pilih **Aktifkan Filter** dari domain asal untuk menghapus pengecualian, lalu muat ulang halaman. Browserin mengecualikan localhost secara otomatis agar server pengembangan tetap bisa dipakai.

Aktifkan **Dual-View** di panel yang sama untuk membandingkan Desktop dan Mobile dengan satu sesi situs. Kolom alamat dan tombol navigasi mengendalikan kedua pane. Tautan dan formulir bekerja di halaman masing-masing. Pilih **Inspektor Desktop** atau **Inspektor Mobile** untuk memeriksa pane terkait. Di **Pane pengukuran**, pilih Desktop atau Mobile, lalu tekan **Ukur Ulang**. Setiap pane menyimpan hasilnya hingga navigasi berikutnya.

Aktifkan **User-Agent iPhone** lalu muat ulang untuk menguji respons situs terhadap user-agent tersebut di pane Mobile. Matikan lalu muat ulang untuk kembali ke user-agent bawaan WebKit. Pane Mobile tetap memakai WebKit sistem beserta kemampuan perangkat dan input yang tersedia.

Di pustaka, buka **Simpan Workspace** untuk menyimpan susunan tab HTTP(S) dan profilnya. Pilihan **Sertakan alamat Ephemeral** menyimpan alamat tab sementara untuk dibuka dalam sesi Ephemeral baru. Browserin memuat tab terpilih lebih dulu dan memuat tab lain saat dipilih.

Tekan `Ctrl+Shift+Y` untuk membuka Web Diagnostics di Konfigurasi Space. Satu alat mengisi panel. Saat dua alat aktif, pilih tab pengaturan masing-masing. Pilih **Ukur Ulang** untuk membaca waktu navigasi terakhir. Pilih **Offline** untuk menguji akses tanpa jaringan ketika cache dan service worker masih tersedia. Pilih **Offline Ketat** untuk melewati keduanya tanpa menghapus data situs. Dalam Dual-View, pilih Desktop, Mobile, atau Keduanya. Tunggu status penerapan sebelum memuat ulang. Pilih Normal untuk reset.

Kelola bookmark dan riwayat dari pustaka atau sidebar yang tersedia. Tinjau tujuan unduhan sebelum memilih berkas. Untuk menguji aplikasi sendiri, gunakan akun uji yang jelas dan buat cadangan sebelum memindahkan data ke versi lain.
