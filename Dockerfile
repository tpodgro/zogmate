# Image du serveur Zogmate (quelques Mo, binaire statique).
#   docker build -t zogmate-server .
#   docker run -d --name zogmate -p 9987:9987/udp -p 9987:9987/tcp -v zogmate-data:/data zogmate-server
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release -p zogmate-server

FROM scratch
COPY --from=build /src/target/release/zogmate-server /zogmate-server
WORKDIR /data
VOLUME /data
EXPOSE 9987/udp 9987/tcp
ENTRYPOINT ["/zogmate-server", "--no-upnp"]
