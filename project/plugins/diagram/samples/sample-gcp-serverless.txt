GCP のサーバーレスの構成図のサンプル。Cloud Load Balancing の後ろに静的ファイルの Cloud Storage と Cloud Run の API を置き、Firestore を読み書きし、時間のかかる処理を Pub/Sub で後回しにする
- 名前、リージョン、サービスを自分の構成に合わせて直し、枠のクラスと並べ方は変えない
- 枠のクラスのファイルは、リポジトリに 1 つだけ置き、GCP のすべての図から取り込む
- 図は `docs/specs/<ノード>/` に置く前提で、取り込みとアイコンを `../../shared/` で指す。置く深さに合わせて `../` を増減する

枠のクラス

`docs/shared/gcp.d2`

```d2
# GCP の構成図の枠。GCP は枠の色の作法を公開していないので、Google の基調の色から明暗どちらでも読める色を選ぶ。塗りは書かずにテーマの色に任せる
classes: {
  gcp-cloud: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#80868B"; stroke-width: 2; font-size: 20}
  }
  project: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#80868B"; stroke-width: 2; stroke-dash: 4; font-size: 18}
  }
  vpc: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#4285F4"; stroke-width: 2; font-size: 18}
  }
  region: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#34A853"; stroke-width: 2; stroke-dash: 4; font-size: 16}
  }
  subnet: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#34A853"; stroke-width: 2; font-size: 16}
  }
  zone: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#F9AB00"; stroke-width: 2; stroke-dash: 5; font-size: 15}
  }
  # 名前を出さずに並べるだけの入れ物
  plain: {
    style: {stroke: transparent; fill: transparent}
  }
  # サービス。枠と塗りを透明にした箱に、アイコンを上、名前を下に置く
  svc: {
    width: 150
    height: 90
    icon.near: top-center
    label.near: bottom-center
    style: {stroke: transparent; fill: transparent; font-size: 13}
  }
}
```

図の本体

`docs/specs/<ノード>/<名前>.deployment.d2`

```d2
...@../../shared/gcp

users: 利用者 {shape: person}

gcp: Google Cloud {
  class: gcp-cloud

  project: プロジェクト {
    class: project

    lb: Cloud Load Balancing {class: svc; icon: ../../shared/icons/gcp/cloud-load-balancing.svg}

    tokyo: asia-northeast1 {
      class: region
      grid-rows: 2
      grid-gap: 60
      gcs: Cloud Storage\n静的ファイル {class: svc; icon: ../../shared/icons/gcp/cloud-storage.svg}
      api: Cloud Run\nAPI {class: svc; icon: ../../shared/icons/gcp/cloud-run.svg}
      db: Firestore {class: svc; icon: ../../shared/icons/gcp/firestore.svg}
      empty: "" {class: plain}
      topic: Pub/Sub\n後回しの処理 {class: svc; icon: ../../shared/icons/gcp/pubsub.svg}
      worker: Cloud Run\n後回しの処理 {class: svc; icon: ../../shared/icons/gcp/cloud-run.svg}
    }
  }
}

users -> gcp.project.lb: HTTPS
gcp.project.lb -> gcp.project.tokyo.gcs: 画面
gcp.project.lb -> gcp.project.tokyo.api: /api
gcp.project.tokyo.api -> gcp.project.tokyo.db: 読み書き
gcp.project.tokyo.api -> gcp.project.tokyo.topic: 積む
gcp.project.tokyo.topic -> gcp.project.tokyo.worker
gcp.project.tokyo.worker -> gcp.project.tokyo.db: 書く
```

アイコン

Google Cloud の公式のアイコン（https://cloud.google.com/icons）の zip から次のファイルを取り出し、`docs/shared/icons/gcp/` に右の名前で置く。主な製品は「core products」の zip にあり、ないものは「legacy」の zip から取る。取得元と版を `docs/shared/icons/gcp/README.md` に書く
- core products の `Unique Icons/Cloud Run/SVG/CloudRun-512-color-rgb.svg` → `cloud-run.svg`
- core products の `Unique Icons/Cloud Storage/SVG/Cloud_Storage-512-color.svg` → `cloud-storage.svg`
- legacy の `cloud_load_balancing/cloud_load_balancing.svg` → `cloud-load-balancing.svg`
- legacy の `firestore/firestore.svg` → `firestore.svg`
- legacy の `pubsub/pubsub.svg` → `pubsub.svg`
