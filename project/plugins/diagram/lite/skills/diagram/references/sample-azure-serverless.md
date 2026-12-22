Azure のサーバーレスの構成図のサンプル。Front Door の後ろに画面の Static Web Apps と API Management を置き、Function App が Cosmos DB を読み書きし、時間のかかる処理を Service Bus で後回しにする
- 名前、リージョン、サービスを自分の構成に合わせて直し、枠のクラスと並べ方は変えない
- 枠のクラスのファイルは、リポジトリに 1 つだけ置き、Azure のすべての図から取り込む
- 図は `docs/specs/<ノード>/` に置く前提で、取り込みとアイコンを `../../shared/` で指す。置く深さに合わせて `../` を増減する

枠のクラス

`docs/shared/azure.d2`

```d2
# Azure の構成図の枠。Azure は枠の色の作法を公開していないので、Microsoft の基調の色から明暗どちらでも読める色を選ぶ。塗りは書かずにテーマの色に任せる
classes: {
  azure: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#8A8886"; stroke-width: 2; font-size: 20}
  }
  resource-group: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#8A8886"; stroke-width: 2; stroke-dash: 4; font-size: 18}
  }
  region: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#0078D4"; stroke-width: 2; stroke-dash: 4; font-size: 18}
  }
  vnet: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#0078D4"; stroke-width: 2; font-size: 16}
  }
  subnet: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#13A10E"; stroke-width: 2; font-size: 15}
  }
  zone: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#8661C5"; stroke-width: 2; stroke-dash: 5; font-size: 15}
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
...@../../shared/azure

users: 利用者 {shape: person}

azure: Azure {
  class: azure

  rg: リソースグループ {
    class: resource-group

    fd: Front Door {class: svc; icon: ../../shared/icons/azure/front-door.svg}

    east: 東日本リージョン（japaneast） {
      class: region
      grid-rows: 2
      grid-gap: 60
      apim: API Management {class: svc; icon: ../../shared/icons/azure/api-management.svg}
      fn: Function App\nAPI の処理 {class: svc; icon: ../../shared/icons/azure/function-app.svg}
      db: Cosmos DB {class: svc; icon: ../../shared/icons/azure/cosmos-db.svg}
      swa: Static Web Apps\n画面 {class: svc; icon: ../../shared/icons/azure/static-web-apps.svg}
      bus: Service Bus\n後回しの処理 {class: svc; icon: ../../shared/icons/azure/service-bus.svg}
      worker: Function App\n後回しの処理 {class: svc; icon: ../../shared/icons/azure/function-app.svg}
    }
  }
}

users -> azure.rg.fd: HTTPS
azure.rg.fd -> azure.rg.east.swa: 画面
azure.rg.fd -> azure.rg.east.apim: /api
azure.rg.east.apim -> azure.rg.east.fn
azure.rg.east.fn -> azure.rg.east.db: 読み書き
azure.rg.east.fn -> azure.rg.east.bus: 積む
azure.rg.east.bus -> azure.rg.east.worker
azure.rg.east.worker -> azure.rg.east.db: 書く
```

アイコン

Azure の公式のアイコン（https://learn.microsoft.com/azure/architecture/icons/）の zip から次のファイルを取り出し、`docs/shared/icons/azure/` に右の名前で置く。取得元と版を `docs/shared/icons/azure/README.md` に書く
- `Azure_Public_Service_Icons/Icons/networking/10073-icon-service-Front-Door-and-CDN-Profiles.svg` → `front-door.svg`
- `Azure_Public_Service_Icons/Icons/web/10042-icon-service-API-Management-Services.svg` → `api-management.svg`
- `Azure_Public_Service_Icons/Icons/compute/10029-icon-service-Function-Apps.svg` → `function-app.svg`
- `Azure_Public_Service_Icons/Icons/databases/10121-icon-service-Azure-Cosmos-DB.svg` → `cosmos-db.svg`
- `Azure_Public_Service_Icons/Icons/web/01007-icon-service-Static-Apps.svg` → `static-web-apps.svg`
- `Azure_Public_Service_Icons/Icons/integration/10836-icon-service-Azure-Service-Bus.svg` → `service-bus.svg`
