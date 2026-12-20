Azure の Web 3 層の構成図のサンプル。利用者から Front Door を通り、Application Gateway の後ろの 2 つのゾーンの仮想マシンから、プライベート エンドポイントで SQL Database へつなぐ
- 名前、リージョン、ゾーン、サービスを自分の構成に合わせて直し、枠のクラスと並べ方は変えない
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
      grid-columns: 2
      grid-gap: 60

      vnet: 仮想ネットワーク {
        class: vnet
        grid-rows: 3
        grid-gap: 40

        gw: サブネット（ゲートウェイ） {
          class: subnet
          agw: Application Gateway {class: svc; icon: ../../shared/icons/azure/application-gateway.svg}
        }

        app: サブネット（アプリ） {
          class: subnet
          grid-columns: 2
          z1: ゾーン 1 {
            class: zone
            vm: 仮想マシン {class: svc; icon: ../../shared/icons/azure/virtual-machine.svg}
          }
          z2: ゾーン 2 {
            class: zone
            vm: 仮想マシン {class: svc; icon: ../../shared/icons/azure/virtual-machine.svg}
          }
        }

        data: サブネット（データ） {
          class: subnet
          pe: プライベート エンドポイント {class: svc; icon: ../../shared/icons/azure/private-endpoint.svg}
        }
      }

      paas: "" {
        class: plain
        grid-rows: 2
        grid-gap: 200
        st: ストレージ アカウント\n静的ファイル {class: svc; icon: ../../shared/icons/azure/storage-account.svg}
        sql: SQL Database {class: svc; icon: ../../shared/icons/azure/sql-database.svg}
      }
    }
  }
}

users -> azure.rg.fd: HTTPS
azure.rg.fd -> azure.rg.east.paas.st: 静的ファイル
azure.rg.fd -> azure.rg.east.vnet.gw.agw
azure.rg.east.vnet.gw.agw -> azure.rg.east.vnet.app.z1.vm
azure.rg.east.vnet.gw.agw -> azure.rg.east.vnet.app.z2.vm
azure.rg.east.vnet.app.z1.vm -> azure.rg.east.vnet.data.pe
azure.rg.east.vnet.app.z2.vm -> azure.rg.east.vnet.data.pe
azure.rg.east.vnet.data.pe -> azure.rg.east.paas.sql
```

アイコン

Azure の公式のアイコン（https://learn.microsoft.com/azure/architecture/icons/）の zip から次のファイルを取り出し、`docs/shared/icons/azure/` に右の名前で置く。取得元と版を `docs/shared/icons/azure/README.md` に書く
- `Azure_Public_Service_Icons/Icons/networking/10073-icon-service-Front-Door-and-CDN-Profiles.svg` → `front-door.svg`
- `Azure_Public_Service_Icons/Icons/networking/10076-icon-service-Application-Gateways.svg` → `application-gateway.svg`
- `Azure_Public_Service_Icons/Icons/compute/10021-icon-service-Virtual-Machine.svg` → `virtual-machine.svg`
- `Azure_Public_Service_Icons/Icons/other/02579-icon-service-Private-Endpoints.svg` → `private-endpoint.svg`
- `Azure_Public_Service_Icons/Icons/databases/10130-icon-service-SQL-Database.svg` → `sql-database.svg`
- `Azure_Public_Service_Icons/Icons/storage/10086-icon-service-Storage-Accounts.svg` → `storage-account.svg`
