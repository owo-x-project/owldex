AWS のサーバーレスの構成図のサンプル。CloudFront の後ろに静的ファイルの S3 と API Gateway を置き、Lambda が DynamoDB を読み書きし、時間のかかる処理を SQS で後回しにする
- 名前、リージョン、サービスを自分の構成に合わせて直し、枠のクラスと並べ方は変えない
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
    cdn: CloudFront {class: svc; icon: ../../shared/icons/aws/cloudfront.svg}
    auth: Cognito\n利用者の認証 {class: svc; icon: ../../shared/icons/aws/cognito.svg}
  }

  tokyo: 東京リージョン（ap-northeast-1） {
    class: region
    grid-rows: 2
    grid-gap: 60
    api: API Gateway {class: svc; icon: ../../shared/icons/aws/api-gateway.svg}
    fn: Lambda\nAPI の処理 {class: svc; icon: ../../shared/icons/aws/lambda.svg}
    db: DynamoDB {class: svc; icon: ../../shared/icons/aws/dynamodb.svg}
    site: S3\n静的ファイル {class: svc; icon: ../../shared/icons/aws/s3.svg}
    queue: SQS\n後回しの処理 {class: svc; icon: ../../shared/icons/aws/sqs.svg}
    worker: Lambda\n後回しの処理 {class: svc; icon: ../../shared/icons/aws/lambda.svg}
  }
}

users -> aws.edge.cdn: HTTPS
users -> aws.edge.auth: サインイン
aws.edge.cdn -> aws.tokyo.site: 画面
aws.edge.cdn -> aws.tokyo.api: /api
aws.tokyo.api -> aws.tokyo.fn
aws.tokyo.fn -> aws.tokyo.db: 読み書き
aws.tokyo.fn -> aws.tokyo.queue: 積む
aws.tokyo.queue -> aws.tokyo.worker
aws.tokyo.worker -> aws.tokyo.db: 書く
```

アイコン

AWS の Architecture Icons（https://aws.amazon.com/architecture/icons/）の zip から次のファイルを取り出し、`docs/shared/icons/aws/` に右の名前で置く。取得元と版を `docs/shared/icons/aws/README.md` に書く
- `Architecture-Service-Icons_<日付>/Arch_Networking-Content-Delivery/48/Arch_Amazon-CloudFront_48.svg` → `cloudfront.svg`
- `Architecture-Service-Icons_<日付>/Arch_Security-Identity/48/Arch_Amazon-Cognito_48.svg` → `cognito.svg`
- `Architecture-Service-Icons_<日付>/Arch_Networking-Content-Delivery/48/Arch_Amazon-API-Gateway_48.svg` → `api-gateway.svg`
- `Architecture-Service-Icons_<日付>/Arch_Compute/48/Arch_AWS-Lambda_48.svg` → `lambda.svg`
- `Architecture-Service-Icons_<日付>/Arch_Databases/48/Arch_Amazon-DynamoDB_48.svg` → `dynamodb.svg`
- `Architecture-Service-Icons_<日付>/Arch_Storage/48/Arch_Amazon-Simple-Storage-Service_48.svg` → `s3.svg`
- `Architecture-Service-Icons_<日付>/Arch_Application-Integration/48/Arch_Amazon-Simple-Queue-Service_48.svg` → `sqs.svg`
