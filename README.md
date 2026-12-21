# RField — Defective Meters Field Visit App

Lightweight Rust (WebAssembly) + Yew + Supabase web app and minimal Android WebView APK for field visit technicians.

## Links
- **Technician Dashboard:** https://venusbaruah.github.io/RField/#/
- **Daily Excel Upload:** https://venusbaruah.github.io/RField/#/upload
- **Android APK Releases:** https://github.com/VenusBaruah/RField/releases

## Features
- **Offline Caching:** Automatically checks a 1-row version stamp on Supabase and downloads full data only when a new Excel/CSV is uploaded.
- **Approval-Gated Re-download:** Technicians can request a manual re-download, which can be approved or rejected from `#/upload`.
- **Interactive Map:** Canvas-rendered Leaflet map with Google tile layer, blinking red active marker, and live green pulsing user location dot.
- **Excel/CSV Upload:** Pure Rust parsing (`calamine` + `csv`) preserving leading zeros and stripping trailing `.0`.
