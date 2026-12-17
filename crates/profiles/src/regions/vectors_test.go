package compose

import (
	"encoding/json"
	"os"
	"strings"
	"testing"
)

const localeEN = "en"

func TestRegionVectors(t *testing.T) {
	names := []string{"", "香港 IPLC 日本", "🇨🇳 台湾", "UK01", "HKG", "USA", "CN2 GIA", "印度尼", "São Paulo", "HongKong", "東京", "臺灣", "plus", "剩余 12 GB", "RUSSIA"}
	for _, region := range Regions {
		code := region.Code
		names = append(names, region.Flag, region.NameZH, region.NameEN, code, code+"01", "a"+code, code+"z", strings.ToLower(code), "中"+code+"_1")
	}
	vectors := make([][2]string, 0, len(names))
	for _, name := range names {
		vectors = append(vectors, [2]string{name, RegionOf(name)})
	}
	file, err := os.Create(os.Getenv("REGION_VECTORS"))
	if err != nil {
		t.Fatal(err)
	}
	defer file.Close()
	encoder := json.NewEncoder(file)
	for _, vector := range vectors {
		if err := encoder.Encode(vector); err != nil {
			t.Fatal(err)
		}
	}
}
