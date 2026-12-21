# Image du serveur ZOGSPEAK (quelques Mo, binaire statique).
#   docker build -t zogspeak-server .
#   docker run -d --name zogspeak -p 9987:9987/udp -p 9987:9987/tcp -v zogspeak-data:/data zogspeak-server
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release -p zogspeak-server

FROM scratch
COPY --from=build /src/target/release/zogspeak-server /zogspeak-server
WORKDIR /data
VOLUME /data
EXPOSE 9987/udp 9987/tcp
ENTRYPOINT ["/zogspeak-server", "--no-upnp"]
