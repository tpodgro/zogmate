# Image du serveur Zogmate (quelques Mo, binaire statique).
#   docker build -t zogmate-server .
#   docker run -d --name zogmate -p 9987:9987/udp -p 9987:9987/tcp -v zogmate-data:/data zogmate-server
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY . .
RUN cargo build --release -p zogmate-server
# Dossier de données appartenant au compte non-root de l'image finale.
RUN mkdir -p /data && chown 10001:10001 /data

FROM scratch
COPY --from=build /src/target/release/zogmate-server /zogmate-server
COPY LICENSE /LICENSE
COPY --from=build --chown=10001:10001 /data /data
WORKDIR /data
VOLUME /data
# Ne tourne pas en root : le serveur n'a besoin d'aucun privilège (port > 1024).
USER 10001:10001
EXPOSE 9987/udp 9987/tcp
ENTRYPOINT ["/zogmate-server", "--no-upnp"]
