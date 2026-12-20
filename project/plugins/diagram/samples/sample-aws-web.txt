AWS の Web 3 層の構成図のサンプル。利用者から CloudFront を通り、2 つの AZ に同じ形で置いた ALB、EC2、RDS へつなぐ
- 名前、リージョン、AZ、サービスを自分の構成に合わせて直し、枠のクラスと並べ方は変えない
- 枠のクラスのファイルは、リポジトリに 1 つだけ置き、AWS のすべての図から取り込む
- 図は `docs/specs/<ノード>/` に置く前提で、取り込みとアイコンを `../../shared/` で指す。置く深さに合わせて `../` を増減する

枠のクラス

`docs/shared/aws.d2`

```d2
# AWS の構成図の枠。枠の色は AWS の構成図の作法に合わせ、塗りは書かずにテーマの色に任せる
classes: {
  # 作法の色（#232F3E）は暗い表示で見えなくなるので、灰色にする
  aws-cloud: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#7D8998"; stroke-width: 2; font-size: 20}
  }
  region: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#00A4A6"; stroke-width: 2; stroke-dash: 4; font-size: 18}
  }
  vpc: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#8C4FFF"; stroke-width: 2; font-size: 18}
  }
  az: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#147EBA"; stroke-width: 2; stroke-dash: 5; font-size: 16}
  }
  public-subnet: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#7AA116"; stroke-width: 2; font-size: 15}
  }
  private-subnet: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#00A4A6"; stroke-width: 2; font-size: 15}
  }
  # Auto Scaling グループやセキュリティグループなど、そのほかのまとまり
  group: {
    label.near: top-left
    style: {border-radius: 0; stroke: "#7D8998"; stroke-width: 2; stroke-dash: 3; font-size: 15}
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
...@../../shared/aws

users: 利用者 {shape: person}

aws: AWS Cloud {
  class: aws-cloud

  edge: "" {
    class: plain
    grid-columns: 2
    dns: Route 53 {class: svc; icon: ../../shared/icons/aws/route-53.svg}
    cdn: CloudFront {class: svc; icon: ../../shared/icons/aws/cloudfront.svg}
  }

  tokyo: 東京リージョン（ap-northeast-1） {
    class: region

    vpc: VPC {
      class: vpc
      grid-columns: 2
      grid-gap: 40

      a: ap-northeast-1a {
        class: az
        grid-rows: 3
        pub: パブリックサブネット {
          class: public-subnet
          alb: ALB {class: svc; icon: ../../shared/icons/aws/elastic-load-balancing.svg}
        }
        app: プライベートサブネット（アプリ） {
          class: private-subnet
          web: EC2 {class: svc; icon: ../../shared/icons/aws/ec2.svg}
        }
        db: プライベートサブネット（データ） {
          class: private-subnet
          rds: RDS（主） {class: svc; icon: ../../shared/icons/aws/rds.svg}
        }
      }

      c: ap-northeast-1c {
        class: az
        grid-rows: 3
        pub: パブリックサブネット {
          class: public-subnet
          alb: ALB {class: svc; icon: ../../shared/icons/aws/elastic-load-balancing.svg}
        }
        app: プライベートサブネット（アプリ） {
          class: private-subnet
          web: EC2 {class: svc; icon: ../../shared/icons/aws/ec2.svg}
        }
        db: プライベートサブネット（データ） {
          class: private-subnet
          rds: RDS（予備） {class: svc; icon: ../../shared/icons/aws/rds.svg}
        }
      }
    }

    s3: S3\n静的ファイル {class: svc; icon: ../../shared/icons/aws/s3.svg}
  }
}

users -> aws.edge.dns: 名前解決
users -> aws.edge.cdn: HTTPS
aws.edge.cdn -> aws.tokyo.s3: 静的ファイル
aws.edge.cdn -> aws.tokyo.vpc.a.pub.alb
aws.tokyo.vpc.a.pub.alb -> aws.tokyo.vpc.a.app.web
aws.tokyo.vpc.c.pub.alb -> aws.tokyo.vpc.c.app.web
aws.tokyo.vpc.a.app.web -> aws.tokyo.vpc.a.db.rds
aws.tokyo.vpc.c.app.web -> aws.tokyo.vpc.a.db.rds
aws.tokyo.vpc.a.db.rds -> aws.tokyo.vpc.c.db.rds: 同期 {style.stroke-dash: 4}
```

アイコン

AWS の Architecture Icons（https://aws.amazon.com/architecture/icons/）の zip から次のファイルを取り出し、`docs/shared/icons/aws/` に右の名前で置く。取得元と版を `docs/shared/icons/aws/README.md` に書く
- `Architecture-Service-Icons_<日付>/Arch_Networking-Content-Delivery/48/Arch_Amazon-Route-53_48.svg` → `route-53.svg`
- `Architecture-Service-Icons_<日付>/Arch_Networking-Content-Delivery/48/Arch_Amazon-CloudFront_48.svg` → `cloudfront.svg`
- `Architecture-Service-Icons_<日付>/Arch_Networking-Content-Delivery/48/Arch_Elastic-Load-Balancing_48.svg` → `elastic-load-balancing.svg`
- `Architecture-Service-Icons_<日付>/Arch_Compute/48/Arch_Amazon-EC2_48.svg` → `ec2.svg`
- `Architecture-Service-Icons_<日付>/Arch_Databases/48/Arch_Amazon-RDS_48.svg` → `rds.svg`
- `Architecture-Service-Icons_<日付>/Arch_Storage/48/Arch_Amazon-Simple-Storage-Service_48.svg` → `s3.svg`
